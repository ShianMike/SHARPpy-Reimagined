//! Nearest-neighbor remapping from native ICON cell centers to a regular grid.

use rayon::prelude::*;

pub(crate) const WIDTH: usize = 2880;
pub(crate) const HEIGHT: usize = 1441;
pub(crate) const SPACING: f64 = 0.125;

const LEAF_SIZE: usize = 16;
const PARALLEL_BUILD_MIN_POINTS: usize = 32 * 1024;

/// Return native cell indices for the 0.125° grid in row-major order. Latitude
/// decreases from 90° to -90° and longitude increases from -180° to 179.875°.
/// Input coordinates are degrees in [-90, 90] and [-180, 180], respectively.
/// Equal distances select the lowest original cell index.
pub(crate) fn nearest_indices(lats: &[f32], lons: &[f32]) -> Result<Vec<u32>, String> {
    if lats.is_empty() || lats.len() != lons.len() {
        return Err("ICON cell latitudes and longitudes must have matching nonzero lengths".into());
    }
    if u32::try_from(lats.len() - 1).is_err() {
        return Err("ICON cell indices exceed the u32 range".into());
    }

    let mut north = 0;
    let mut south = 0;
    for (index, (&lat, &lon)) in lats.iter().zip(lons).enumerate() {
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return Err(format!(
                "invalid ICON coordinates at cell {index} ({lat}, {lon})"
            ));
        }
        if lat > lats[north] {
            north = index;
        }
        if lat < lats[south] {
            south = index;
        }
    }

    let mut cells = Vec::new();
    cells
        .try_reserve_exact(lats.len())
        .map_err(|err| format!("cannot allocate ICON cell tree ({err})"))?;
    lats.par_iter()
        .zip(lons)
        .enumerate()
        .map(|(index, (&lat, &lon))| Cell::from_degrees(lat.into(), lon.into(), index as u32))
        .collect_into_vec(&mut cells);

    let longitudes: Vec<_> = (0..WIDTH)
        .map(|column| longitude_sin_cos(-180.0 + column as f64 * SPACING))
        .collect();
    let mut indices = vec![0; WIDTH * HEIGHT];
    // Distance to a pole depends only on latitude. The first native
    // cell at the extreme latitude wins regardless of longitude.
    indices[..WIDTH].fill(north as u32);
    indices[(HEIGHT - 1) * WIDTH..].fill(south as u32);
    let rows = &mut indices[WIDTH..(HEIGHT - 1) * WIDTH];
    // Avoid building a second index on coarse meshes. The normal
    // 2,949,120-cell ICON grid has more than one million sources.
    if cells.len() >= 1_000_000 && fill_dense_rows(&cells, lats, lons, &longitudes, rows) {
        return Ok(indices);
    }

    build_tree(&mut cells);
    rows.par_chunks_mut(WIDTH)
        .enumerate()
        .for_each(|(row_index, row)| {
            let lat = 90.0 - (row_index + 1) as f64 * SPACING;
            let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
            for (index, &(sin_lon, cos_lon)) in row.iter_mut().zip(&longitudes) {
                *index = nearest_index(&cells, [cos_lat * cos_lon, cos_lat * sin_lon, sin_lat]);
            }
        });
    Ok(indices)
}

/// Try the dense global mesh first. A sparse or incomplete mesh can leave
/// targets outside the search radius. In that case the tree overwrites
/// all interior rows, including any already filled here.
fn fill_dense_rows(
    cells: &[Cell],
    lats: &[f32],
    lons: &[f32],
    longitudes: &[(f64, f64)],
    rows: &mut [u32],
) -> bool {
    // Bucket by the nearest target row and column before tree construction
    // reorders the cells. Both the latitude and longitude steps are exact
    // multiples of 1/8 degree. The two dateline aliases share column zero.
    let mut bands = vec![Vec::new(); HEIGHT];
    for cell in cells {
        let i = cell.index as usize;
        let row = ((90.0 - f64::from(lats[i])) / SPACING).round() as usize;
        let col = ((180.0 + f64::from(lons[i])) / SPACING).round() as usize % WIDTH;
        bands[row].push((col as u16, cell.index));
    }

    // In radians, a skipped band is at least 1.5 steps away in latitude.
    // For a longitude gap d <= pi/2, chord distance is at least
    // cos(lat) * sin(d) >= cos(lat) * 2d/pi (distance to the meridian).
    // Beyond pi/2 it is at least cos(lat), even in the last non-polar row.
    // Use 1.6 > pi/2 for the column span and accept only distances below
    // 0.99 steps, leaving room for roundoff and all possible ties.
    let cutoff = (0.99 * SPACING.to_radians()).powi(2);
    rows.par_chunks_mut(WIDTH).enumerate().all(|(offset, row)| {
        let i = offset + 1;
        let lat = 90.0 - i as f64 * SPACING;
        let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
        let radius = (1.6 / cos_lat).ceil() as usize;
        let targets: Vec<_> = longitudes
            .iter()
            .map(|&(s, c)| [cos_lat * c, cos_lat * s, sin_lat])
            .collect();
        let mut best: Vec<_> = (0..WIDTH)
            .map(|_| Nearest {
                distance_squared: f64::INFINITY,
                index: u32::MAX,
            })
            .collect();

        for band in &bands[i - 1..=i + 1] {
            for &(column, index) in band {
                let center = WIDTH + usize::from(column);
                let cell = &cells[index as usize];
                for x in center - radius..=center + radius {
                    let j = x % WIDTH;
                    best[j].consider(cell, &targets[j]);
                }
            }
        }
        for (dest, winner) in row.iter_mut().zip(&best) {
            if winner.distance_squared >= cutoff {
                return false;
            }
            *dest = winner.index;
        }
        true
    })
}

fn longitude_sin_cos(lon: f64) -> (f64, f64) {
    if lon.abs() == 180.0 {
        (0.0, -1.0)
    } else {
        lon.to_radians().sin_cos()
    }
}

struct Cell {
    point: [f64; 3],
    index: u32,
    split_axis: u8,
}

impl Cell {
    fn from_degrees(lat: f64, lon: f64, index: u32) -> Self {
        let point = if lat.abs() == 90.0 {
            [0.0, 0.0, lat.signum()]
        } else {
            let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
            let (sin_lon, cos_lon) = longitude_sin_cos(lon);
            [cos_lat * cos_lon, cos_lat * sin_lon, sin_lat]
        };
        Self {
            point,
            index,
            split_axis: 0,
        }
    }
}

// Each subtree occupies a contiguous slice, with its split point at the median.
// Small leaves are scanned directly so queries can reuse adjacent cache lines.
fn build_tree(cells: &mut [Cell]) {
    let len = cells.len();
    if len <= LEAF_SIZE {
        return;
    }
    let axis = widest_axis(cells);
    let (left, median, right) = cells.select_nth_unstable_by(len / 2, |a, b| {
        a.point[axis]
            .total_cmp(&b.point[axis])
            .then_with(|| a.index.cmp(&b.index))
    });
    median.split_axis = axis as u8;
    if len >= PARALLEL_BUILD_MIN_POINTS {
        rayon::join(|| build_tree(left), || build_tree(right));
    } else {
        build_tree(left);
        build_tree(right);
    }
}

fn widest_axis(cells: &[Cell]) -> usize {
    let mut lower = cells[0].point;
    let mut upper = lower;
    for cell in &cells[1..] {
        for axis in 0..3 {
            lower[axis] = lower[axis].min(cell.point[axis]);
            upper[axis] = upper[axis].max(cell.point[axis]);
        }
    }
    let spreads = [
        upper[0] - lower[0],
        upper[1] - lower[1],
        upper[2] - lower[2],
    ];
    let mut axis = 0;
    for candidate in 1..3 {
        if spreads[candidate] > spreads[axis] {
            axis = candidate;
        }
    }
    axis
}

struct Nearest {
    distance_squared: f64,
    index: u32,
}

impl Nearest {
    fn consider(&mut self, cell: &Cell, target: &[f64; 3]) {
        let dx = target[0] - cell.point[0];
        let dy = target[1] - cell.point[1];
        let dz = target[2] - cell.point[2];
        let distance_squared = dx * dx + dy * dy + dz * dz;
        if distance_squared < self.distance_squared
            || (distance_squared == self.distance_squared && cell.index < self.index)
        {
            self.distance_squared = distance_squared;
            self.index = cell.index;
        }
    }
}

fn nearest_index(cells: &[Cell], target: [f64; 3]) -> u32 {
    // Chord distance increases monotonically with angular distance on the sphere.
    let mut best = Nearest {
        distance_squared: f64::INFINITY,
        index: u32::MAX,
    };
    search(cells, &target, &mut best);
    best.index
}

fn search(cells: &[Cell], target: &[f64; 3], best: &mut Nearest) {
    if cells.len() <= LEAF_SIZE {
        for cell in cells {
            best.consider(cell, target);
        }
        return;
    }

    let (left, partition) = cells.split_at(cells.len() / 2);
    let (median, right) = partition.split_first().unwrap();
    best.consider(median, target);
    let axis = usize::from(median.split_axis);
    let delta = target[axis] - median.point[axis];
    let (near, far) = if delta < 0.0 {
        (left, right)
    } else {
        (right, left)
    };
    search(near, target, best);
    // The splitting plane bounds the far subtree. Include equality so that a
    // tied cell with a smaller native index can still win.
    if delta * delta <= best.distance_squared {
        search(far, target, best);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_row_matches_tree_at_the_dateline_and_rejects_uncovered_cells() {
        let lats = [89.875_f32; 9];
        let lons = [180.0_f32, -180., -135., -90., -45., 0., 45., 90., 135.];
        let mut cells: Vec<_> = lats
            .iter()
            .zip(lons)
            .enumerate()
            .map(|(i, (&lat, lon))| Cell::from_degrees(lat.into(), lon.into(), i as u32))
            .collect();
        let longitudes: Vec<_> = (0..WIDTH)
            .map(|j| longitude_sin_cos(-180.0 + j as f64 * SPACING))
            .collect();
        let mut row = vec![u32::MAX; WIDTH];
        assert!(!fill_dense_rows(
            &cells[..2],
            &lats,
            &lons,
            &longitudes,
            &mut row
        ));
        assert!(fill_dense_rows(&cells, &lats, &lons, &longitudes, &mut row));
        assert_eq!(row[0], 0);
        build_tree(&mut cells);
        let (s, c) = 89.875_f64.to_radians().sin_cos();
        for (&actual, &(sin_lon, cos_lon)) in row.iter().zip(&longitudes) {
            assert_eq!(actual, nearest_index(&cells, [c * cos_lon, c * sin_lon, s]));
        }
    }

    #[test]
    fn tree_matches_brute_force_near_poles_and_dateline() {
        let mut cells: Vec<_> = (0..257)
            .map(|index| {
                let lat = ((index * 73 + 11) % 179) as f64 - 89.0;
                let lon = ((index * 149 + 17) % 359) as f64 - 179.0;
                Cell::from_degrees(lat, lon, index)
            })
            .collect();
        build_tree(&mut cells);

        for lat in [-90.0, -89.875, -82.0, -30.0, 0.0, 20.0, 79.0, 89.875, 90.0] {
            for lon in [-180.0, -179.875, -90.0, -0.125, 0.0, 90.0, 179.875, 180.0] {
                let target = Cell::from_degrees(lat, lon, 0).point;
                let expected = cells
                    .iter()
                    .map(|cell| {
                        let distance_squared: f64 = cell
                            .point
                            .iter()
                            .zip(target)
                            .map(|(&x, y)| {
                                let delta = x - y;
                                delta * delta
                            })
                            .sum();
                        (distance_squared, cell.index)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
                    .unwrap()
                    .1;
                assert_eq!(nearest_index(&cells, target), expected, "at ({lat}, {lon})");
            }
        }
    }

    #[test]
    fn dateline_aliases_tie_across_tree_splits() {
        let mut cells: Vec<_> = (0..3 * LEAF_SIZE)
            .map(|index| {
                let lon = if index % 2 == 0 { 180.0 } else { -180.0 };
                Cell::from_degrees(0.0, lon, index as u32)
            })
            .collect();
        build_tree(&mut cells);
        assert_eq!(nearest_index(&cells, [-1.0, 0.0, 0.0]), 0);
    }

    #[test]
    fn search_finds_neighbor_across_dateline_near_north_pole() {
        let cells = [
            Cell::from_degrees(89.875, -179.875, 0),
            Cell::from_degrees(89.75, 179.875, 1),
            Cell::from_degrees(90.0, 0.0, 2),
        ];
        let target = Cell::from_degrees(89.875, 179.875, 0).point;
        assert_eq!(nearest_index(&cells, target), 0);
    }

    #[test]
    fn output_rows_follow_grid_order_and_use_one_index_per_pole() {
        let lats = [89.75, 89.75, -89.75, -89.75, 0.0, 0.0, 0.0, 0.125, -0.125];
        let lons = [
            117.0, -11.0, -13.0, 141.0, -180.0, -179.875, 179.875, -180.0, -180.0,
        ];
        let indices = nearest_indices(&lats, &lons).unwrap();
        assert_eq!(indices.len(), WIDTH * HEIGHT);
        assert!(indices[..WIDTH].iter().all(|&index| index == 0));
        assert!(indices[(HEIGHT - 1) * WIDTH..]
            .iter()
            .all(|&index| index == 2));

        let equator = (HEIGHT / 2) * WIDTH;
        assert_eq!(indices[equator - WIDTH], 7);
        assert_eq!(indices[equator], 4);
        assert_eq!(indices[equator + 1], 5);
        assert_eq!(indices[equator + WIDTH - 1], 6);
        assert_eq!(indices[equator + WIDTH], 8);
    }

    #[test]
    fn rejects_invalid_coordinate_slices() {
        assert!(nearest_indices(&[], &[]).is_err());
        assert!(nearest_indices(&[0.0], &[]).is_err());
        assert!(nearest_indices(&[f32::NAN], &[0.0]).is_err());
        assert!(nearest_indices(&[0.0], &[f32::INFINITY]).is_err());
        assert!(nearest_indices(&[90.125], &[0.0]).is_err());
        assert!(nearest_indices(&[0.0], &[-180.125]).is_err());
    }
}
