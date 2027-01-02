//! Bounded reuse of ecCodes geometry lookups, never decoded field values.

use super::{c_long, GridPoint};
use std::collections::HashMap;

const GRID_POINT_CACHE_MAX: usize = 256;
const NONE: u16 = u16::MAX;
const _: () = assert!(GRID_POINT_CACHE_MAX < NONE as usize);

#[inline]
fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct GridFingerprint {
    digest: [u8; 16],
    point_count: c_long,
}

impl GridFingerprint {
    pub(super) fn new(hash: &str, point_count: c_long) -> Option<Self> {
        if hash.len() != 32 || point_count <= 0 {
            return None;
        }
        let mut digest = [0; 16];
        for (byte, pair) in digest.iter_mut().zip(hash.as_bytes().as_chunks::<2>().0) {
            let high = hex_nibble(pair[0])?;
            let low = hex_nibble(pair[1])?;
            *byte = (high << 4) | low;
        }
        Some(Self {
            digest,
            point_count,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct PointKey {
    grid: GridFingerprint,
    latitude_bits: u64,
    longitude_bits: u64,
}

impl PointKey {
    fn new(grid: GridFingerprint, latitude: f64, longitude: f64) -> Self {
        Self {
            grid,
            latitude_bits: latitude.to_bits(),
            longitude_bits: longitude.to_bits(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct LruNode {
    key: PointKey,
    point: GridPoint,
    prev: u16,
    next: u16,
}

#[derive(Debug)]
pub(super) struct GridPointCache {
    nodes: Vec<LruNode>,
    index: HashMap<PointKey, u16>,
    head: u16,
    tail: u16,
}

impl Default for GridPointCache {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            index: HashMap::new(),
            head: NONE,
            tail: NONE,
        }
    }
}

impl GridPointCache {
    fn move_to_tail(&mut self, slot: u16) {
        if self.tail == slot {
            return;
        }
        let prev = self.nodes[slot as usize].prev;
        let next = self.nodes[slot as usize].next;
        if prev != NONE {
            self.nodes[prev as usize].next = next;
        } else {
            self.head = next;
        }
        if next != NONE {
            self.nodes[next as usize].prev = prev;
        }
        self.nodes[slot as usize].prev = self.tail;
        self.nodes[slot as usize].next = NONE;
        if self.tail != NONE {
            self.nodes[self.tail as usize].next = slot;
        } else {
            self.head = slot;
        }
        self.tail = slot;
    }

    pub(super) fn get(
        &mut self,
        grid: GridFingerprint,
        latitude: f64,
        longitude: f64,
    ) -> Option<GridPoint> {
        let key = PointKey::new(grid, latitude, longitude);
        let &slot = self.index.get(&key)?;
        self.move_to_tail(slot);
        Some(self.nodes[slot as usize].point)
    }

    pub(super) fn insert(
        &mut self,
        grid: GridFingerprint,
        latitude: f64,
        longitude: f64,
        point: GridPoint,
    ) {
        if point.index < 0 || i128::from(point.index) >= i128::from(grid.point_count) {
            return;
        }
        let key = PointKey::new(grid, latitude, longitude);
        if let Some(&slot) = self.index.get(&key) {
            self.nodes[slot as usize].point = point;
            self.move_to_tail(slot);
            return;
        }
        if self.nodes.len() >= GRID_POINT_CACHE_MAX {
            let evict = self.head;
            debug_assert_ne!(evict, NONE);
            let old_key = self.nodes[evict as usize].key;
            self.index.remove(&old_key);
            self.nodes[evict as usize].key = key;
            self.nodes[evict as usize].point = point;
            self.index.insert(key, evict);
            self.move_to_tail(evict);
            return;
        }
        let slot = self.nodes.len() as u16;
        self.nodes.push(LruNode {
            key,
            point,
            prev: self.tail,
            next: NONE,
        });
        if self.tail != NONE {
            self.nodes[self.tail as usize].next = slot;
        } else {
            self.head = slot;
        }
        self.tail = slot;
        self.index.insert(key, slot);
    }

    pub(super) fn clear(&mut self) {
        self.nodes.clear();
        self.index.clear();
        self.head = NONE;
        self.tail = NONE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn requires_a_complete_eccodes_fingerprint_and_positive_point_count() {
        for hash in [
            "",
            "message:1234",
            "0123456789abcdef0123456789abcdeg",
            "é123456789abcdef0123456789abcdef",
        ] {
            assert!(GridFingerprint::new(hash, 100).is_none());
        }
        assert!(GridFingerprint::new(HASH, 0).is_none());
        assert!(GridFingerprint::new(HASH, -1).is_none());
        assert_eq!(
            GridFingerprint::new(HASH, 100),
            GridFingerprint::new(&HASH.to_uppercase(), 100)
        );
    }

    #[test]
    fn cache_uses_exact_grid_coordinate_bits_and_bounds_indexes() {
        let grid = GridFingerprint::new(HASH, 100).unwrap();
        let mut cache = GridPointCache::default();
        let point = GridPoint {
            index: 12,
            latitude: 35.2,
            longitude: -97.4,
        };
        cache.insert(grid, 35.18, -97.44, point);
        assert_eq!(cache.get(grid, 35.18, -97.44).unwrap().index, 12);
        assert!(cache.get(grid, 35.180000001, -97.44).is_none());
        assert!(cache.get(grid, 35.18, -97.440000001).is_none());
        assert!(cache
            .get(GridFingerprint::new(HASH, 101).unwrap(), 35.18, -97.44)
            .is_none());
        assert!(cache
            .get(
                GridFingerprint::new("1123456789abcdef0123456789abcdef", 100).unwrap(),
                35.18,
                -97.44
            )
            .is_none());
        for index in [-1, 100] {
            cache.insert(grid, 0.0, 0.0, GridPoint { index, ..point });
            assert!(cache.get(grid, 0.0, 0.0).is_none());
        }
        cache.insert(grid, -0.0, 0.0, point);
        assert!(cache.get(grid, 0.0, 0.0).is_none());
        assert!(cache.get(grid, -0.0, 0.0).is_some());
        cache.clear();
        assert!(cache.get(grid, 35.18, -97.44).is_none());
    }

    #[test]
    fn cache_is_bounded_and_refreshes_the_least_recently_used_entry() {
        let grid = GridFingerprint::new(HASH, 1000).unwrap();
        let mut cache = GridPointCache::default();
        for index in 0..GRID_POINT_CACHE_MAX {
            cache.insert(
                grid,
                0.0,
                index as f64,
                GridPoint {
                    index: index as i32,
                    latitude: 0.0,
                    longitude: index as f64,
                },
            );
        }
        assert!(cache.get(grid, 0.0, 0.0).is_some());
        cache.insert(
            grid,
            1.0,
            0.0,
            GridPoint {
                index: 500,
                latitude: 1.0,
                longitude: 0.0,
            },
        );
        assert_eq!(cache.nodes.len(), GRID_POINT_CACHE_MAX);
        assert!(cache.get(grid, 0.0, 1.0).is_none());
        assert!(cache.get(grid, 0.0, 0.0).is_some());
        let inserted = cache
            .get(grid, 1.0, 0.0)
            .expect("newly inserted entry must remain retrievable after eviction");
        assert_eq!(inserted.index, 500);
        assert_eq!(inserted.latitude, 1.0);
        assert_eq!(inserted.longitude, 0.0);
    }

    #[test]
    fn intrusive_lru_matches_vec_deque_reference_over_mixed_workload() {
        use std::collections::VecDeque;

        #[derive(Default)]
        struct RefCache(VecDeque<(PointKey, GridPoint)>);

        impl RefCache {
            fn get(&mut self, grid: GridFingerprint, lat: f64, lon: f64) -> Option<GridPoint> {
                let key = PointKey::new(grid, lat, lon);
                let pos = self.0.iter().position(|(c, _)| *c == key)?;
                let entry = self.0.remove(pos).unwrap();
                let point = entry.1;
                self.0.push_back(entry);
                Some(point)
            }

            fn insert(&mut self, grid: GridFingerprint, lat: f64, lon: f64, point: GridPoint) {
                if point.index < 0 || i128::from(point.index) >= i128::from(grid.point_count) {
                    return;
                }
                let key = PointKey::new(grid, lat, lon);
                if let Some(pos) = self.0.iter().position(|(c, _)| *c == key) {
                    self.0.remove(pos);
                }
                self.0.push_back((key, point));
                if self.0.len() > GRID_POINT_CACHE_MAX {
                    self.0.pop_front();
                }
            }
        }

        let g1 = GridFingerprint::new(HASH, 500).unwrap();
        let g2 = GridFingerprint::new(&HASH.to_uppercase(), 501).unwrap();
        assert_ne!(g1, g2);
        let mut ref_cache = RefCache::default();
        let mut opt_cache = GridPointCache::default();
        let mut saw_capacity_eviction = false;
        let mut hits = 0;
        let mut misses = 0;

        for step in 0_u64..1000 {
            let g = if step % 3 == 0 { g1 } else { g2 };
            let key_step = if step % 8 == 4 { step - 3 } else { step };
            let bucket = (key_step.wrapping_mul(37) % 320) as i32;
            let lat = 30.0 + (bucket % 20) as f64 * 0.1;
            let lon = -100.0 + (bucket / 20) as f64 * 0.1;
            if step % 4 == 0 {
                let expected = ref_cache.get(g, lat, lon).map(|p| p.index);
                if expected.is_some() {
                    hits += 1;
                } else {
                    misses += 1;
                }
                assert_eq!(opt_cache.get(g, lat, lon).map(|p| p.index), expected);
            } else {
                let idx = if step % 59 == 0 { 600 } else { bucket };
                let pt = GridPoint {
                    index: idx,
                    latitude: lat,
                    longitude: lon,
                };
                let prev_len = ref_cache.0.len();
                let is_new_valid = i128::from(idx) < i128::from(g.point_count)
                    && ref_cache
                        .0
                        .iter()
                        .all(|(k, _)| *k != PointKey::new(g, lat, lon));
                ref_cache.insert(g, lat, lon, pt);
                opt_cache.insert(g, lat, lon, pt);
                if is_new_valid && prev_len == GRID_POINT_CACHE_MAX {
                    saw_capacity_eviction = true;
                }
            }
            if step == 700 {
                assert_eq!(opt_cache.nodes.len(), GRID_POINT_CACHE_MAX);
                ref_cache.0.clear();
                opt_cache.clear();
            }
        }
        assert!(saw_capacity_eviction);
        assert!(hits > 0 && misses > 0);
        for g in [g1, g2] {
            for bucket in 0..320 {
                let lat = 30.0 + (bucket % 20) as f64 * 0.1;
                let lon = -100.0 + (bucket / 20) as f64 * 0.1;
                assert_eq!(
                    opt_cache.get(g, lat, lon).map(|p| p.index),
                    ref_cache.get(g, lat, lon).map(|p| p.index)
                );
            }
        }
    }

    #[test]
    fn resetting_inventories_also_discards_retained_grid_indexes() {
        let mut cache = super::super::InventoryCache::default();
        let grid = GridFingerprint::new(HASH, 100).unwrap();
        cache.grid_points.insert(
            grid,
            35.18,
            -97.44,
            GridPoint {
                index: 12,
                latitude: 35.2,
                longitude: -97.4,
            },
        );
        cache.clear(false);
        assert!(cache.grid_points.get(grid, 35.18, -97.44).is_none());
    }
}
