//! Exact request and grid-cell results. Key by the current compressed bytes, never by
//! modification time alone, and keep only the small final column matrices.
use super::{DecodedPoint, GridPoint, COLUMN_COUNT};
use std::collections::VecDeque;

const MAX_POINTS: usize = 16;
pub(super) const MAX_VALUES: usize = COLUMN_COUNT * 512;

pub(super) type Fingerprint = [u8; 32];

pub(super) fn fingerprint(bytes: &[u8]) -> Fingerprint {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .try_into()
        .expect("SHA-256 has 32 bytes")
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Key {
    content: Fingerprint,
    latitude: u64,
    longitude: u64,
    missing: Option<u64>,
}

impl Key {
    pub(super) fn new(content: Fingerprint, point: (f64, f64), missing: Option<f64>) -> Self {
        Self {
            content,
            latitude: point.0.to_bits(),
            longitude: point.1.to_bits(),
            missing: missing.map(f64::to_bits),
        }
    }
}

// A pressure cell alone cannot identify a column with a separate surface grid.
pub(super) fn lookup_cell(
    inventory: &super::GribInventory,
    grid: &str,
    key: &Key,
    generation: u64,
    selected: GridPoint,
) -> Option<DecodedPoint> {
    if !inventory.uses_only_grid(grid) {
        return None;
    }
    let mut cache = super::inventory_cache();
    if !cache.enabled || generation != cache.generation {
        return None;
    }
    cache.decoded_points.get_cell(key, selected)
}

#[derive(Debug)]
struct Entry {
    key: Key,
    point: DecodedPoint,
    selected: Option<GridPoint>,
}

#[derive(Debug, Default)]
pub(super) struct PointCache(VecDeque<Entry>);

impl PointCache {
    pub(super) fn get(&mut self, key: &Key) -> Option<DecodedPoint> {
        let index = self.0.iter().position(|entry| &entry.key == key)?;
        Some(self.promote(index))
    }

    // The caller has established that every field uses the same grid.
    pub(super) fn get_cell(&mut self, key: &Key, selected: GridPoint) -> Option<DecodedPoint> {
        let index = self.0.iter().position(|entry| {
            entry.key.content == key.content
                && entry.key.missing == key.missing
                && entry.selected.is_some_and(|cell| {
                    cell.index == selected.index
                        && cell.latitude.to_bits() == selected.latitude.to_bits()
                        && cell.longitude.to_bits() == selected.longitude.to_bits()
                })
        })?;
        Some(self.promote(index))
    }

    fn promote(&mut self, index: usize) -> DecodedPoint {
        let entry = self.0.remove(index).expect("cache entry exists");
        let point = entry.point.clone();
        self.0.push_back(entry);
        point
    }

    pub(super) fn insert(&mut self, key: Key, point: &DecodedPoint, selected: Option<GridPoint>) {
        if point.matrix.len() > MAX_VALUES {
            return;
        }
        self.0.retain(|entry| entry.key != key);
        if self.0.len() == MAX_POINTS {
            self.0.pop_front();
        }
        self.0.push_back(Entry {
            key,
            point: point.clone(),
            selected,
        });
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_grid_in_the_same_or_a_later_message_rules_out_cell_reuse() {
        use super::super::{GribInventory, InventoryField, InventoryMessage, MessageBoundary};
        let field = |grid: &str| InventoryField {
            field_index: 0,
            order: 0,
            pressure_field: None,
            surface_field: None,
            grid_key: grid.to_owned(),
            missing_value: None,
            wind_rotation: Default::default(),
        };
        let message = |fields| InventoryMessage {
            boundary: MessageBoundary {
                offset: 0,
                length: 20,
                edition: 2,
            },
            fields,
        };
        let mut inventory = GribInventory {
            messages: vec![message(vec![field("a"), field("a")])],
            content: None,
        };
        assert!(inventory.uses_only_grid("a"));
        inventory.messages[0].fields[1] = field("b");
        assert!(!inventory.uses_only_grid("a"));
        inventory.messages[0].fields.pop();
        inventory.messages.push(message(vec![field("b")]));
        assert!(!inventory.uses_only_grid("a"));
    }

    #[test]
    fn reuse_requires_the_same_bytes_point_and_missing_convention() {
        let mut cache = PointCache::default();
        let content = fingerprint(b"GRIB A 7777");
        let point = DecodedPoint {
            matrix: vec![900.0; COLUMN_COUNT],
            level_count: 1,
            selected_latitude: 35.0,
            selected_longitude: -97.0,
            surface_relative_vorticity: None,
            surface_merged: true,
            below_ground_levels_removed: 0,
        };
        let key = || Key::new(content, (35.0, -97.0), Some(-9999.0));
        let cell = GridPoint {
            index: 27,
            latitude: 35.0,
            longitude: -97.0,
        };
        cache.insert(key(), &point, Some(cell));
        let nearby = Key::new(content, (35.01, -97.0), Some(-9999.0));
        assert_eq!(cache.get_cell(&nearby, cell).as_ref(), Some(&point));
        assert!(cache
            .get_cell(&nearby, GridPoint { index: 28, ..cell })
            .is_none());
        assert!(cache
            .get_cell(
                &nearby,
                GridPoint {
                    latitude: 35.1,
                    ..cell
                }
            )
            .is_none());
        assert!(cache
            .get_cell(&Key::new(content, (35.0, -97.0), None), cell)
            .is_none());
        assert!(cache
            .get_cell(
                &Key::new(fingerprint(b"GRIB B 7777"), (35.0, -97.0), Some(-9999.0)),
                cell
            )
            .is_none());
        let mut read = cache.get(&key()).unwrap();
        read.matrix[0] = 800.0;
        assert_eq!(cache.get(&key()), Some(point));
        for different in [
            Key::new(fingerprint(b"GRIB B 7777"), (35.0, -97.0), Some(-9999.0)),
            Key::new(content, (35.01, -97.0), Some(-9999.0)),
            Key::new(content, (35.0, -97.0), None),
        ] {
            assert!(cache.get(&different).is_none());
        }
        cache.clear();
        assert!(cache.get(&key()).is_none());
    }

    #[test]
    fn recent_columns_survive_eviction_and_oversized_columns_are_not_retained() {
        let mut cache = PointCache::default();
        let key = |index| Key::new(fingerprint(b"GRIB 7777"), (index as f64, -97.0), None);
        let mut point = DecodedPoint {
            matrix: vec![900.0; COLUMN_COUNT * 512],
            level_count: 512,
            selected_latitude: 35.0,
            selected_longitude: -97.0,
            surface_relative_vorticity: None,
            surface_merged: true,
            below_ground_levels_removed: 0,
        };
        for index in 0..MAX_POINTS {
            cache.insert(key(index), &point, None);
        }
        assert!(cache.get(&key(0)).is_some());
        cache.insert(key(MAX_POINTS), &point, None);
        assert!(cache.get(&key(1)).is_none());
        assert!(cache.get(&key(0)).is_some());
        assert!(cache.get(&key(MAX_POINTS)).is_some());

        point.matrix.extend([900.0; COLUMN_COUNT]);
        point.level_count += 1;
        cache.insert(key(MAX_POINTS + 1), &point, None);
        assert!(cache.get(&key(MAX_POINTS + 1)).is_none());
        for index in 2..MAX_POINTS {
            assert!(cache.get(&key(index)).is_some());
        }
        assert!(cache.get(&key(0)).is_some());
        assert!(cache.get(&key(MAX_POINTS)).is_some());
    }
}
