//! Bounded immutable source fields, with independent owners for shared work.
use std::{
    collections::HashMap,
    hash::Hash,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};

const NONE: usize = usize::MAX;

struct Flight<V> {
    value: Mutex<Option<Result<Arc<V>, WaitError>>>,
    changed: Condvar,
    users: AtomicUsize,
    ready: AtomicBool,
}

impl<V> Flight<V> {
    fn try_join_transient(&self) -> bool {
        let mut users = self.users.load(Ordering::Relaxed);
        // One remaining user is the producer. A new consumer needs a new flight.
        while users > 1 {
            match self.users.compare_exchange_weak(
                users,
                users + 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return true,
                Err(current) => users = current,
            }
        }
        false
    }
}

struct Slot<K, V> {
    key: Option<Arc<K>>,
    flight: Option<Arc<Flight<V>>>,
    bytes: usize,
    generation: u64,
    prev: usize,
    next: usize,
}

struct State<K, V> {
    entries: HashMap<Arc<K>, usize>,
    slots: Vec<Slot<K, V>>,
    free: Vec<usize>,
    head: usize,
    tail: usize,
    next_generation: u64,
    bytes: usize,
}

impl<K: Eq + Hash, V> State<K, V> {
    fn link_tail(&mut self, index: usize) {
        let old_tail = self.tail;
        self.slots[index].prev = old_tail;
        self.slots[index].next = NONE;
        if old_tail != NONE {
            self.slots[old_tail].next = index;
        } else {
            self.head = index;
        }
        self.tail = index;
    }

    fn unlink(&mut self, index: usize) {
        let prev = self.slots[index].prev;
        let next = self.slots[index].next;
        if prev != NONE {
            self.slots[prev].next = next;
        } else {
            self.head = next;
        }
        if next != NONE {
            self.slots[next].prev = prev;
        } else {
            self.tail = prev;
        }
        self.slots[index].prev = NONE;
        self.slots[index].next = NONE;
    }

    fn promote(&mut self, index: usize) {
        if self.tail != index {
            self.unlink(index);
            self.link_tail(index);
        }
    }

    fn insert_slot(&mut self, key: Arc<K>, flight: Arc<Flight<V>>) -> (usize, u64) {
        let generation = self.next_generation;
        self.next_generation = self.next_generation.wrapping_add(1).max(1);
        let index = if let Some(reused) = self.free.pop() {
            self.slots[reused] = Slot {
                key: Some(Arc::clone(&key)),
                flight: Some(flight),
                bytes: 0,
                generation,
                prev: NONE,
                next: NONE,
            };
            reused
        } else {
            let created = self.slots.len();
            self.slots.push(Slot {
                key: Some(Arc::clone(&key)),
                flight: Some(flight),
                bytes: 0,
                generation,
                prev: NONE,
                next: NONE,
            });
            created
        };
        self.entries.insert(key, index);
        self.link_tail(index);
        (index, generation)
    }

    fn remove_slot(&mut self, index: usize) {
        self.unlink(index);
        let slot = &mut self.slots[index];
        if let Some(key) = slot.key.take() {
            self.entries.remove(&key);
        }
        slot.flight = None;
        self.bytes -= slot.bytes;
        slot.bytes = 0;
        slot.generation = 0;
        self.free.push(index);
    }
}

pub(crate) struct Cache<K, V> {
    state: Mutex<State<K, V>>,
    budget: usize,
    capacity: usize,
}

pub(crate) struct Ticket<K: Eq + Hash + Clone, V> {
    cache: Arc<Cache<K, V>>,
    entry: Option<(usize, u64)>,
    flight: Arc<Flight<V>>,
    pub leader: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WaitError {
    Cancelled,
    Abandoned,
    Failed(String),
}

impl<K: Eq + Hash + Clone, V> Cache<K, V> {
    pub fn new(budget: usize, capacity: usize) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                entries: HashMap::new(),
                slots: Vec::new(),
                free: Vec::new(),
                head: NONE,
                tail: NONE,
                next_generation: 1,
                bytes: 0,
            }),
            budget,
            capacity,
        })
    }

    pub fn reserve(self: &Arc<Self>, key: Option<K>) -> Ticket<K, V> {
        self.reserve_with(key, false)
    }

    /// Reserve a consumer ticket and, for a new flight, a separate producer.
    pub fn reserve_transient(self: &Arc<Self>, key: K) -> (Ticket<K, V>, Option<Ticket<K, V>>) {
        let ticket = self.reserve_with(Some(key), true);
        if ticket.leader {
            let consumer = Ticket {
                cache: Arc::clone(self),
                entry: None,
                flight: Arc::clone(&ticket.flight),
                leader: false,
            };
            (consumer, Some(ticket))
        } else {
            (ticket, None)
        }
    }

    fn reserve_with(self: &Arc<Self>, key: Option<K>, transient: bool) -> Ticket<K, V> {
        let mut state = self.state.lock().unwrap();
        if let Some(key_ref) = &key {
            if let Some(&slot_index) = state.entries.get(key_ref) {
                let slot_flight = state.slots[slot_index]
                    .flight
                    .as_ref()
                    .expect("occupied cache slot has a flight");
                let joined = if transient {
                    slot_flight.try_join_transient()
                } else {
                    slot_flight.users.fetch_add(1, Ordering::Relaxed);
                    true
                };
                if joined {
                    let flight = Arc::clone(slot_flight);
                    let generation = state.slots[slot_index].generation;
                    state.promote(slot_index);
                    return Ticket {
                        cache: Arc::clone(self),
                        entry: Some((slot_index, generation)),
                        flight,
                        leader: false,
                    };
                }
                // The previous request left its producer with no consumers.
                state.remove_slot(slot_index);
            }
        }
        let flight = Arc::new(Flight {
            value: Mutex::new(None),
            changed: Condvar::new(),
            users: AtomicUsize::new(if transient { 2 } else { 1 }),
            ready: AtomicBool::new(false),
        });
        if key.is_some() && state.entries.len() >= self.capacity {
            let mut cursor = state.head;
            while cursor != NONE {
                let is_ready = state.slots[cursor]
                    .flight
                    .as_ref()
                    .is_some_and(|candidate| candidate.ready.load(Ordering::Acquire));
                if is_ready {
                    state.remove_slot(cursor);
                    break;
                }
                cursor = state.slots[cursor].next;
            }
        }
        let entry = key
            .filter(|_| state.entries.len() < self.capacity)
            .map(|owned_key| state.insert_slot(Arc::new(owned_key), Arc::clone(&flight)));
        Ticket {
            cache: Arc::clone(self),
            entry,
            flight,
            leader: true,
        }
    }

    pub fn clear(&self) {
        let mut state = self.state.lock().unwrap();
        state.entries.clear();
        state.slots.clear();
        state.free.clear();
        state.head = NONE;
        state.tail = NONE;
        state.bytes = 0;
    }

    fn finish(
        &self,
        slot_index: usize,
        generation: u64,
        flight: &Arc<Flight<V>>,
        bytes: usize,
        success: bool,
    ) {
        let mut state = self.state.lock().unwrap();
        let matches = state.slots.get(slot_index).is_some_and(|slot| {
            slot.generation == generation
                && slot
                    .flight
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, flight))
        });
        if !matches {
            return; // An explicit clear must not be undone by an older producer.
        }
        if !success || bytes > self.budget {
            state.remove_slot(slot_index);
            return;
        }
        let previous = state.slots[slot_index].bytes;
        state.slots[slot_index].bytes = bytes;
        let mut total = (state.bytes - previous) as u128 + bytes as u128;
        let budget = self.budget as u128;
        let mut cursor = state.head;
        while total > budget && cursor != NONE {
            let next = state.slots[cursor].next;
            let slot_bytes = state.slots[cursor].bytes;
            if slot_bytes > 0 {
                total -= slot_bytes as u128;
                state.slots[cursor].bytes = 0;
                state.remove_slot(cursor);
            }
            cursor = next;
        }
        state.bytes = total as usize;
    }
}

impl<K: Eq + Hash + Clone, V> Ticket<K, V> {
    pub fn shared(&self) -> bool {
        self.flight.users.load(Ordering::Relaxed) > 1
    }

    pub fn complete(&self, value: Result<V, String>, bytes: usize) {
        self.finish(value.map(Arc::new).map_err(WaitError::Failed), Some(bytes));
    }

    /// Deliver a result only to callers that already hold this flight.
    pub fn complete_transient(self, value: V) {
        // Retire the key before a consumer can observe the result and reserve it again.
        if let Some((slot_index, generation)) = self.entry {
            self.cache
                .finish(slot_index, generation, &self.flight, 0, false);
        }
        self.finish(Ok(Arc::new(value)), None);
    }

    fn finish(&self, value: Result<Arc<V>, WaitError>, bytes: Option<usize>) {
        let success = value.is_ok();
        let mut stored = self.flight.value.lock().unwrap();
        if stored.is_some() {
            return;
        }
        *stored = Some(value);
        self.flight.ready.store(true, Ordering::Release);
        drop(stored);
        if let (Some((slot_index, generation)), Some(bytes)) = (self.entry, bytes) {
            self.cache
                .finish(slot_index, generation, &self.flight, bytes, success);
        }
        self.flight.changed.notify_all();
    }

    pub fn wait(&self, cancelled: impl Fn() -> Result<bool, String>) -> Result<Arc<V>, WaitError> {
        loop {
            // A Python callback can acquire the GIL. Never call it while holding
            // a cache lock that a producer attached to Python may need.
            if cancelled().map_err(WaitError::Failed)? {
                return Err(WaitError::Cancelled);
            }
            let value = self.flight.value.lock().unwrap();
            if let Some(result) = &*value {
                return result.clone();
            }
            drop(
                self.flight
                    .changed
                    .wait_timeout(value, Duration::from_millis(50))
                    .unwrap(),
            );
        }
    }
}

impl<K: Eq + Hash + Clone, V> Drop for Ticket<K, V> {
    fn drop(&mut self) {
        if self.leader && !self.flight.ready.load(Ordering::Acquire) {
            self.finish(Err(WaitError::Abandoned), Some(0));
        }
        self.flight.users.fetch_sub(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_flights_retire_when_consumers_leave_or_the_result_is_ready() {
        let cache = Cache::<u8, u8>::new(0, 1);
        let (consumer, producer) = cache.reserve_transient(1);
        let producer = producer.unwrap();
        drop(consumer);
        assert!(!producer.shared());

        let (consumer, replacement) = cache.reserve_transient(1);
        let replacement = replacement.unwrap();
        producer.complete_transient(7);
        let (follower, new_producer) = cache.reserve_transient(1);
        assert!(new_producer.is_none());
        replacement.complete_transient(8);
        assert_eq!(*consumer.wait(|| Ok(false)).unwrap(), 8);
        assert_eq!(*follower.wait(|| Ok(false)).unwrap(), 8);
        assert!(cache.reserve_transient(1).1.is_some());
    }

    #[test]
    fn shares_fields_preserves_independent_cancellation_and_retries_failed_producers() {
        let cache = Cache::<u8, Vec<f32>>::new(16, 8);
        let owner = cache.reserve(Some(1));
        let follower = cache.reserve(Some(1));
        assert!(owner.leader && !follower.leader && owner.shared());
        assert!(follower.wait(|| Ok(true)).is_err());
        owner.complete(Ok(vec![1., 2.]), 8);
        assert_eq!(&*follower.wait(|| Ok(false)).unwrap(), &[1., 2.]);
        drop(owner);
        assert!(!cache.reserve(Some(1)).leader);
        let failed = cache.reserve(Some(2));
        drop(failed);
        assert!(cache.reserve(Some(2)).leader);
    }

    #[test]
    fn evicts_by_bytes_and_clear_does_not_retain_an_old_inflight_result() {
        let cache = Cache::<u8, Vec<f32>>::new(8, 8);
        cache.reserve(Some(1)).complete(Ok(vec![1., 2.]), 8);
        cache.reserve(Some(2)).complete(Ok(vec![3., 4.]), 8);
        assert!(cache.reserve(Some(1)).leader);
        let old = cache.reserve(Some(3));
        cache.clear();
        old.complete(Ok(vec![5.]), 4);
        assert!(cache.reserve(Some(3)).leader);
        assert_eq!(cache.state.lock().unwrap().bytes, 0);
    }

    #[test]
    fn concurrent_consumers_wake_after_success_without_sharing_mutable_output() {
        let cache = Cache::<u8, Vec<f32>>::new(32, 8);
        let owner = cache.reserve(Some(1));
        std::thread::scope(|scope| {
            let follower = cache.reserve(Some(1));
            let thread = scope.spawn(move || follower.wait(|| Ok(false)).unwrap());
            owner.complete(Ok(vec![7.]), 4);
            assert_eq!(&*thread.join().unwrap(), &[7.]);
        });
    }

    #[test]
    fn metadata_capacity_and_oversized_values_do_not_block_existing_consumers() {
        let cache = Cache::<u8, Vec<f32>>::new(8, 1);
        let first = cache.reserve(Some(1));
        let follower = cache.reserve(Some(1));
        let bypass = cache.reserve(Some(2));
        bypass.complete(Ok(vec![3.]), 4);
        assert_eq!(cache.state.lock().unwrap().entries.len(), 1);
        first.complete(Ok(vec![1., 2., 3.]), 12);
        assert_eq!(&*follower.wait(|| Ok(false)).unwrap(), &[1., 2., 3.]);
        assert_eq!(cache.state.lock().unwrap().bytes, 0);
        assert!(cache.reserve(Some(1)).leader);
    }

    #[test]
    fn consumer_callback_can_finish_a_producer_without_lock_inversion() {
        let cache = Cache::<u8, u8>::new(8, 1);
        let owner = cache.reserve(Some(1));
        let follower = cache.reserve(Some(1));
        assert_eq!(
            *follower
                .wait(|| {
                    owner.complete(Ok(7), 1);
                    Ok(false)
                })
                .unwrap(),
            7
        );
        assert_eq!(follower.wait(|| Ok(true)), Err(WaitError::Cancelled));
    }

    #[test]
    fn parity_arena_lru_cache_matches_reference_across_eviction_floats_and_unicode() {
        use std::collections::{HashMap, VecDeque};

        struct RefCache<K, V> {
            entries: HashMap<K, (Option<Result<V, String>>, usize)>,
            order: VecDeque<K>,
            bytes: usize,
            budget: usize,
            capacity: usize,
        }
        impl<K: Eq + Hash + Clone, V: Clone> RefCache<K, V> {
            fn new(budget: usize, capacity: usize) -> Self {
                Self {
                    entries: HashMap::new(),
                    order: VecDeque::new(),
                    bytes: 0,
                    budget,
                    capacity,
                }
            }
            fn reserve_and_complete(
                &mut self,
                key: Option<K>,
                val: Result<V, String>,
                size: usize,
            ) -> bool {
                if let Some(k) = &key {
                    if self.entries.contains_key(k) {
                        self.order.retain(|item| item != k);
                        self.order.push_back(k.clone());
                        return false;
                    }
                }
                if key.is_some() && self.entries.len() >= self.capacity {
                    if let Some(pos) = self.order.iter().position(|k| self.entries[k].0.is_some()) {
                        let old = self.order.remove(pos).unwrap();
                        if let Some((_, b)) = self.entries.remove(&old) {
                            self.bytes -= b;
                        }
                    }
                }
                let stored_key = key.filter(|_| self.entries.len() < self.capacity);
                if let Some(k) = &stored_key {
                    self.entries.insert(k.clone(), (None, 0));
                    self.order.push_back(k.clone());
                }
                let ok = val.is_ok();
                if let Some(k) = &stored_key {
                    if !ok || size > self.budget {
                        self.entries.remove(k);
                        self.order.retain(|item| item != k);
                    } else {
                        self.entries.get_mut(k).unwrap().0 = Some(val);
                        self.entries.get_mut(k).unwrap().1 = size;
                        self.bytes += size;
                        while self.bytes > self.budget {
                            let Some(pos) = self.order.iter().position(|ik| self.entries[ik].1 > 0)
                            else {
                                break;
                            };
                            let evicted = self.order.remove(pos).unwrap();
                            if let Some((_, b)) = self.entries.remove(&evicted) {
                                self.bytes -= b;
                            }
                        }
                    }
                }
                true
            }
        }

        for (budget, capacity) in [(0, 0), (8, 1), (24, 4)] {
            let opt = Cache::<String, Vec<f32>>::new(budget, capacity);
            let mut reference = RefCache::<String, Vec<f32>>::new(budget, capacity);

            let special_payload = vec![
                0.0_f32,
                -0.0_f32,
                f32::NAN,
                f32::from_bits(0xffc0_0123),
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::MIN_POSITIVE,
            ];
            type OpCase<'a> = (Option<&'a str>, Result<Vec<f32>, &'a str>, usize);
            let ops: Vec<OpCase<'_>> = vec![
                (None, Ok(special_payload.clone()), 4),
                (Some(""), Ok(special_payload.clone()), 8),
                (Some("storm-thetae-500mb"), Ok(vec![-0.0, 1.5]), 8),
                (Some(""), Ok(vec![9.0]), 8),
                (Some("dup-fail-alpha"), Err("decode error: dp < 0"), 8),
                (Some("oversized-beta"), Ok(vec![1.0; 16]), 64),
                (Some("evict-1"), Ok(special_payload.clone()), 8),
                (Some("evict-2"), Ok(vec![-0.0_f32, f32::NEG_INFINITY]), 16),
                (Some("storm-thetae-500mb"), Ok(special_payload.clone()), 8),
                (Some("evict-2"), Ok(vec![]), 0),
            ];

            for (raw_key, res, sz) in ops {
                let key_opt = raw_key.map(str::to_owned);
                let ref_leader = reference.reserve_and_complete(
                    key_opt.clone(),
                    res.clone().map_err(str::to_owned),
                    sz,
                );
                let ticket = opt.reserve(key_opt);
                assert_eq!(ticket.leader, ref_leader);
                if ticket.leader {
                    ticket.complete(res.clone().map_err(str::to_owned), sz);
                    if let Ok(expected) = &res {
                        let got = ticket.wait(|| Ok(false)).unwrap();
                        let got_bits: Vec<u32> = got.iter().map(|v| v.to_bits()).collect();
                        let exp_bits: Vec<u32> = expected.iter().map(|v| v.to_bits()).collect();
                        assert_eq!(got_bits, exp_bits);
                    } else {
                        assert_eq!(
                            ticket.wait(|| Ok(false)),
                            Err(WaitError::Failed(res.unwrap_err().to_owned()))
                        );
                    }
                } else {
                    let got = ticket.wait(|| Ok(false)).unwrap();
                    let exp = reference.entries[raw_key.unwrap()]
                        .0
                        .as_ref()
                        .unwrap()
                        .as_ref()
                        .unwrap();
                    let got_bits: Vec<u32> = got.iter().map(|v| v.to_bits()).collect();
                    let exp_bits: Vec<u32> = exp.iter().map(|v| v.to_bits()).collect();
                    assert_eq!(got_bits, exp_bits);
                }
                let st = opt.state.lock().unwrap();
                assert_eq!(st.bytes, reference.bytes);
                assert_eq!(st.entries.len(), reference.entries.len());
            }
        }

        // Regression test: u128 total accumulator avoids usize overflow at usize::MAX budget.
        let max_cache = Cache::<u8, u8>::new(usize::MAX, 4);
        max_cache.reserve(Some(1)).complete(Ok(1), usize::MAX - 10);
        max_cache.reserve(Some(2)).complete(Ok(2), 20);
        assert!(max_cache.reserve(Some(1)).leader);
        assert!(!max_cache.reserve(Some(2)).leader);
        assert_eq!(max_cache.state.lock().unwrap().bytes, 20);
    }
}
