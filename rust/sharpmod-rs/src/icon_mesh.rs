//! Nearest-neighbor remapping from native ICON cell centers to a regular grid.

use rayon::prelude::*;

pub(crate) const WIDTH: usize = 2880;
pub(crate) const HEIGHT: usize = 1441;
pub(crate) const SPACING: f64 = 0.125;

const LEAF_SIZE: usize = 16;
const PARALLEL_BUILD_MIN_POINTS: usize = 32 * 1024;
const DENSE_THRESHOLD: usize = 1_000_000;
const VALIDATE_CHUNK: usize = 65_536;
const NUM_STRIPS: usize = 16;
const DENSE_ROW_BAND: usize = 16;

type PoleSpan = (f32, usize, f32, usize);
type CoordErr = (usize, f32, f32);

fn validate_and_poles(lats: &[f32], lons: &[f32]) -> Result<(usize, usize), String> {
    if lats.len() < VALIDATE_CHUNK * 2 {
        let mut north = 0usize;
        let mut south = 0usize;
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
        return Ok((north, south));
    }

    let chunks: Vec<Result<PoleSpan, CoordErr>> = lats
        .par_chunks(VALIDATE_CHUNK)
        .zip(lons.par_chunks(VALIDATE_CHUNK))
        .enumerate()
        .map(|(chunk_idx, (lat_chunk, lon_chunk))| {
            let base = chunk_idx * VALIDATE_CHUNK;
            let mut max_lat = lat_chunk[0];
            let mut north = base;
            let mut min_lat = lat_chunk[0];
            let mut south = base;
            for (offset, (&lat, &lon)) in lat_chunk.iter().zip(lon_chunk).enumerate() {
                if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                    return Err((base + offset, lat, lon));
                }
                if lat > max_lat {
                    max_lat = lat;
                    north = base + offset;
                }
                if lat < min_lat {
                    min_lat = lat;
                    south = base + offset;
                }
            }
            Ok((max_lat, north, min_lat, south))
        })
        .collect();

    reduce_pole_chunks(chunks)
}

fn reduce_pole_chunks(chunks: Vec<Result<PoleSpan, CoordErr>>) -> Result<(usize, usize), String> {
    let mut max_lat = f32::NEG_INFINITY;
    let mut north = 0usize;
    let mut min_lat = f32::INFINITY;
    let mut south = 0usize;
    for item in chunks {
        match item {
            Err((index, lat, lon)) => {
                return Err(format!(
                    "invalid ICON coordinates at cell {index} ({lat}, {lon})"
                ));
            }
            Ok((c_max, c_north, c_min, c_south)) => {
                if c_max > max_lat {
                    max_lat = c_max;
                    north = c_north;
                }
                if c_min < min_lat {
                    min_lat = c_min;
                    south = c_south;
                }
            }
        }
    }
    Ok((north, south))
}

/// Validate coordinates, locate polar cells, and build CSR row bands in-place
/// inside a single `Vec<Cell>` so peak memory stays below the pre-existing
/// `Vec<Cell>` + `Vec<Vec<(u16, u32)>>` layout and KD-tree fallback reuses the
/// same allocation without copying.
fn build_dense_bands(
    lats: &[f32],
    lons: &[f32],
) -> Result<(usize, usize, Vec<Cell>, Vec<usize>), String> {
    let mut rows_of_cell = Vec::new();
    rows_of_cell
        .try_reserve_exact(lats.len())
        .map_err(|err| format!("cannot allocate ICON row index ({err})"))?;
    rows_of_cell.resize(lats.len(), 0u16);

    let chunk_meta: Vec<Result<(PoleSpan, Vec<u32>), CoordErr>> = lats
        .par_chunks(VALIDATE_CHUNK)
        .zip(lons.par_chunks(VALIDATE_CHUNK))
        .zip(rows_of_cell.par_chunks_mut(VALIDATE_CHUNK))
        .enumerate()
        .map(|(chunk_idx, ((lat_chunk, lon_chunk), row_chunk))| {
            let base = chunk_idx * VALIDATE_CHUNK;
            let mut max_lat = lat_chunk[0];
            let mut north = base;
            let mut min_lat = lat_chunk[0];
            let mut south = base;
            let mut counts = vec![0u32; HEIGHT];
            for (offset, ((&lat, &lon), row_dst)) in lat_chunk
                .iter()
                .zip(lon_chunk)
                .zip(row_chunk.iter_mut())
                .enumerate()
            {
                if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                    return Err((base + offset, lat, lon));
                }
                if lat > max_lat {
                    max_lat = lat;
                    north = base + offset;
                }
                if lat < min_lat {
                    min_lat = lat;
                    south = base + offset;
                }
                let row = ((90.0 - f64::from(lat)) / SPACING).round() as usize;
                *row_dst = row as u16;
                counts[row] += 1;
            }
            Ok(((max_lat, north, min_lat, south), counts))
        })
        .collect();

    let mut band_offsets = vec![0usize; HEIGHT + 1];
    let mut pole_chunks = Vec::with_capacity(chunk_meta.len());
    for item in chunk_meta {
        match item {
            Err(err) => {
                pole_chunks.push(Err(err));
                break;
            }
            Ok((poles, counts)) => {
                pole_chunks.push(Ok(poles));
                for (row, &c) in counts.iter().enumerate() {
                    band_offsets[row + 1] += c as usize;
                }
            }
        }
    }
    let (north, south) = reduce_pole_chunks(pole_chunks)?;

    for row in 0..HEIGHT {
        band_offsets[row + 1] += band_offsets[row];
    }

    let mut cells = Vec::new();
    cells
        .try_reserve_exact(lats.len())
        .map_err(|err| format!("cannot allocate ICON cell tree ({err})"))?;
    cells.resize(
        lats.len(),
        Cell {
            point: [0.0; 3],
            index: 0,
            col: 0,
            split_axis: 0,
        },
    );

    // Partition rows into balanced cell-count strips so polar and equatorial
    // strips perform equal `sin_cos` work while writing to disjoint slices.
    let mut strip_ranges = Vec::with_capacity(NUM_STRIPS);
    let mut start_row = 0usize;
    for s in 0..NUM_STRIPS {
        if start_row >= HEIGHT {
            break;
        }
        let remaining_strips = NUM_STRIPS - s;
        let remaining_cells = lats.len() - band_offsets[start_row];
        let target_offset = band_offsets[start_row] + remaining_cells.div_ceil(remaining_strips);
        let mut end_row = start_row + 1;
        while end_row < HEIGHT && band_offsets[end_row] < target_offset {
            end_row += 1;
        }
        strip_ranges.push((start_row, end_row));
        start_row = end_row;
    }
    if start_row < HEIGHT {
        if let Some(last) = strip_ranges.last_mut() {
            last.1 = HEIGHT;
        }
    }

    let mut strip_slices: Vec<(usize, usize, &mut [Cell])> = Vec::with_capacity(strip_ranges.len());
    let mut remaining = cells.as_mut_slice();
    for (s_row, e_row) in strip_ranges {
        let len = band_offsets[e_row] - band_offsets[s_row];
        let (head, tail) = remaining.split_at_mut(len);
        strip_slices.push((s_row, e_row, head));
        remaining = tail;
    }

    strip_slices
        .into_par_iter()
        .for_each(|(s_row, e_row, dst_strip)| {
            if dst_strip.is_empty() {
                return;
            }
            let strip_base = band_offsets[s_row];
            let mut heads: Vec<usize> = band_offsets[s_row..e_row]
                .iter()
                .map(|&off| off - strip_base)
                .collect();
            let start_u16 = s_row as u16;
            let span_u16 = (e_row - s_row) as u16;
            for (index, &row_u16) in rows_of_cell.iter().enumerate() {
                let local = row_u16.wrapping_sub(start_u16);
                if local < span_u16 {
                    let local_row = usize::from(local);
                    let lat_d = f64::from(lats[index]);
                    let lon_d = f64::from(lons[index]);
                    let col = ((180.0 + lon_d) / SPACING).round() as usize % WIDTH;
                    let pos = heads[local_row];
                    dst_strip[pos] = Cell {
                        point: point_from_degrees(lat_d, lon_d),
                        index: index as u32,
                        col: col as u16,
                        split_axis: 0,
                    };
                    heads[local_row] = pos + 1;
                }
            }
        });

    drop(rows_of_cell);
    Ok((north, south, cells, band_offsets))
}

#[inline]
fn consider_slice(
    best_dist: &mut [f64],
    best_idx: &mut [u32],
    targets_x: &[f64],
    targets_y: &[f64],
    [cx, cy]: [f64; 2],
    dz2: f64,
    cell_index: u32,
) {
    for ((d_slot, i_slot), (&tx, &ty)) in best_dist
        .iter_mut()
        .zip(best_idx.iter_mut())
        .zip(targets_x.iter().zip(targets_y))
    {
        let dx = tx - cx;
        let dy = ty - cy;
        let d2 = dx * dx + dy * dy + dz2;
        if d2 <= *d_slot && (d2 < *d_slot || cell_index < *i_slot) {
            *d_slot = d2;
            *i_slot = cell_index;
        }
    }
}

fn fill_dense_rows_csr(
    band_cells: &[Cell],
    band_offsets: &[usize],
    longitudes: &[(f64, f64)],
    rows: &mut [u32],
) -> bool {
    // In radians, a skipped band is at least 1.5 steps away in latitude.
    // For a longitude gap d <= pi/2, chord distance is at least
    // cos(lat) * sin(d) >= cos(lat) * 2d/pi (distance to the meridian).
    // Beyond pi/2 it is at least cos(lat), even in the last non-polar row.
    // Use 1.6 > pi/2 for the column span and accept only distances below
    // 0.99 steps, leaving room for roundoff and all possible ties.
    let cutoff = (0.99 * SPACING.to_radians()).powi(2);
    rows.par_chunks_mut(WIDTH * DENSE_ROW_BAND)
        .enumerate()
        .all(|(band_idx, row_band)| {
            let first_offset = band_idx * DENSE_ROW_BAND;
            let mut targets_x = [0.0_f64; WIDTH];
            let mut targets_y = [0.0_f64; WIDTH];
            let mut best_dist = [f64::INFINITY; WIDTH];
            let mut best_idx = [u32::MAX; WIDTH];
            for (sub, row) in row_band.as_chunks_mut::<WIDTH>().0.iter_mut().enumerate() {
                let i = first_offset + sub + 1;
                let lat = 90.0 - i as f64 * SPACING;
                let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
                let radius = (1.6 / cos_lat).ceil() as usize;
                for ((tx, ty), &(s, c)) in targets_x
                    .iter_mut()
                    .zip(targets_y.iter_mut())
                    .zip(longitudes)
                {
                    *tx = cos_lat * c;
                    *ty = cos_lat * s;
                }
                best_dist.fill(f64::INFINITY);
                best_idx.fill(u32::MAX);

                let window_cells = &band_cells[band_offsets[i - 1]..band_offsets[i + 2]];
                if 2 * radius + 1 >= WIDTH {
                    for cell in window_cells {
                        let [cx, cy, cz] = cell.point;
                        let dz = sin_lat - cz;
                        consider_slice(
                            &mut best_dist,
                            &mut best_idx,
                            &targets_x,
                            &targets_y,
                            [cx, cy],
                            dz * dz,
                            cell.index,
                        );
                    }
                } else {
                    for cell in window_cells {
                        let [cx, cy, cz] = cell.point;
                        let dz = sin_lat - cz;
                        let dz2 = dz * dz;
                        let col = usize::from(cell.col);
                        if col >= radius && col + radius < WIDTH {
                            let lo = col - radius;
                            let hi = col + radius + 1;
                            consider_slice(
                                &mut best_dist[lo..hi],
                                &mut best_idx[lo..hi],
                                &targets_x[lo..hi],
                                &targets_y[lo..hi],
                                [cx, cy],
                                dz2,
                                cell.index,
                            );
                        } else if col < radius {
                            let wrap_lo = WIDTH + col - radius;
                            let head_hi = col + radius + 1;
                            consider_slice(
                                &mut best_dist[wrap_lo..WIDTH],
                                &mut best_idx[wrap_lo..WIDTH],
                                &targets_x[wrap_lo..WIDTH],
                                &targets_y[wrap_lo..WIDTH],
                                [cx, cy],
                                dz2,
                                cell.index,
                            );
                            consider_slice(
                                &mut best_dist[..head_hi],
                                &mut best_idx[..head_hi],
                                &targets_x[..head_hi],
                                &targets_y[..head_hi],
                                [cx, cy],
                                dz2,
                                cell.index,
                            );
                        } else {
                            let tail_lo = col - radius;
                            let wrap_hi = col + radius + 1 - WIDTH;
                            consider_slice(
                                &mut best_dist[tail_lo..WIDTH],
                                &mut best_idx[tail_lo..WIDTH],
                                &targets_x[tail_lo..WIDTH],
                                &targets_y[tail_lo..WIDTH],
                                [cx, cy],
                                dz2,
                                cell.index,
                            );
                            consider_slice(
                                &mut best_dist[..wrap_hi],
                                &mut best_idx[..wrap_hi],
                                &targets_x[..wrap_hi],
                                &targets_y[..wrap_hi],
                                [cx, cy],
                                dz2,
                                cell.index,
                            );
                        }
                    }
                }

                for ((dest, &d2), &winner_idx) in row.iter_mut().zip(&best_dist).zip(&best_idx) {
                    if d2 >= cutoff {
                        return false;
                    }
                    *dest = winner_idx;
                }
            }
            true
        })
}

/// Return native cell indices for the 0.125° grid in row-major order. Latitude
/// decreases from 90° to -90° and longitude increases from -180° to 179.875°.
/// Input coordinates are degrees in [-90, 90] and [-180, 180], respectively.
/// Equal distances select the lowest original cell index.
pub(crate) fn nearest_indices(lats: &[f32], lons: &[f32]) -> Result<Vec<u32>, String> {
    nearest_indices_with_threshold(lats, lons, DENSE_THRESHOLD)
}

fn nearest_indices_with_threshold(
    lats: &[f32],
    lons: &[f32],
    dense_threshold: usize,
) -> Result<Vec<u32>, String> {
    if lats.is_empty() || lats.len() != lons.len() {
        return Err("ICON cell latitudes and longitudes must have matching nonzero lengths".into());
    }
    if u32::try_from(lats.len() - 1).is_err() {
        return Err("ICON cell indices exceed the u32 range".into());
    }

    let longitudes: Vec<_> = (0..WIDTH)
        .map(|column| longitude_sin_cos(-180.0 + column as f64 * SPACING))
        .collect();

    // Avoid building a second index on coarse meshes. The normal
    // 2,949,120-cell ICON grid has more than one million sources.
    let (north, south, mut cells) = if lats.len() >= dense_threshold {
        let (north, south, cells, band_offsets) = build_dense_bands(lats, lons)?;
        let mut indices = vec![0u32; WIDTH * HEIGHT];
        indices[..WIDTH].fill(north as u32);
        indices[(HEIGHT - 1) * WIDTH..].fill(south as u32);
        let rows = &mut indices[WIDTH..(HEIGHT - 1) * WIDTH];
        if fill_dense_rows_csr(&cells, &band_offsets, &longitudes, rows) {
            return Ok(indices);
        }
        (north, south, cells)
    } else {
        let (north, south) = validate_and_poles(lats, lons)?;
        let mut cells = Vec::new();
        cells
            .try_reserve_exact(lats.len())
            .map_err(|err| format!("cannot allocate ICON cell tree ({err})"))?;
        lats.par_iter()
            .zip(lons)
            .enumerate()
            .map(|(index, (&lat, &lon))| Cell::from_degrees(lat.into(), lon.into(), index as u32))
            .collect_into_vec(&mut cells);
        (north, south, cells)
    };

    let mut indices = vec![0u32; WIDTH * HEIGHT];
    // Distance to a pole depends only on latitude. The first native
    // cell at the extreme latitude wins regardless of longitude.
    indices[..WIDTH].fill(north as u32);
    indices[(HEIGHT - 1) * WIDTH..].fill(south as u32);
    let rows = &mut indices[WIDTH..(HEIGHT - 1) * WIDTH];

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
#[cfg(test)]
fn fill_dense_rows(
    cells: &[Cell],
    lats: &[f32],
    lons: &[f32],
    longitudes: &[(f64, f64)],
    rows: &mut [u32],
) -> bool {
    let mut counts = vec![0usize; HEIGHT];
    for cell in cells {
        let i = cell.index as usize;
        let row = ((90.0 - f64::from(lats[i])) / SPACING).round() as usize;
        counts[row] += 1;
    }
    let mut band_offsets = vec![0usize; HEIGHT + 1];
    for r in 0..HEIGHT {
        band_offsets[r + 1] = band_offsets[r] + counts[r];
    }
    let mut heads = band_offsets[..HEIGHT].to_vec();
    let mut band_cells = vec![
        Cell {
            point: [0.0; 3],
            index: 0,
            col: 0,
            split_axis: 0,
        };
        cells.len()
    ];
    for cell in cells {
        let i = cell.index as usize;
        let row = ((90.0 - f64::from(lats[i])) / SPACING).round() as usize;
        let col = ((180.0 + f64::from(lons[i])) / SPACING).round() as usize % WIDTH;
        let pos = heads[row];
        band_cells[pos] = Cell {
            point: cell.point,
            index: cell.index,
            col: col as u16,
            split_axis: 0,
        };
        heads[row] = pos + 1;
    }
    fill_dense_rows_csr(&band_cells, &band_offsets, longitudes, rows)
}

#[inline]
fn longitude_sin_cos(lon: f64) -> (f64, f64) {
    if lon.abs() == 180.0 {
        (0.0, -1.0)
    } else {
        lon.to_radians().sin_cos()
    }
}

#[inline]
fn point_from_degrees(lat: f64, lon: f64) -> [f64; 3] {
    if lat.abs() == 90.0 {
        [0.0, 0.0, lat.signum()]
    } else {
        let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
        let (sin_lon, cos_lon) = longitude_sin_cos(lon);
        [cos_lat * cos_lon, cos_lat * sin_lon, sin_lat]
    }
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug))]
struct Cell {
    point: [f64; 3],
    index: u32,
    col: u16,
    split_axis: u8,
}

const _: () = assert!(std::mem::size_of::<Cell>() == 32);

impl Cell {
    fn from_degrees(lat: f64, lon: f64, index: u32) -> Self {
        Self {
            point: point_from_degrees(lat, lon),
            index,
            col: 0,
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

    #[test]
    fn parallel_validation_and_dense_bands_preserve_ties_errors_and_wraparound() {
        // Multi-chunk (>= 2 * VALIDATE_CHUNK) pole tie-breaking and earliest-index error reporting.
        let n = VALIDATE_CHUNK * 3 + 19;
        let mut lats = vec![12.5_f32; n];
        let lons = vec![-45.0_f32; n];
        lats[17] = 89.5;
        lats[VALIDATE_CHUNK + 5] = 89.5; // tied north pole in later chunk
        lats[VALIDATE_CHUNK + 9] = -88.25;
        lats[VALIDATE_CHUNK * 2 + 3] = -88.25; // tied south pole in later chunk
        assert_eq!(
            validate_and_poles(&lats, &lons).unwrap(),
            (17, VALIDATE_CHUNK + 9)
        );
        let (b_north, b_south, _, _) = build_dense_bands(&lats, &lons).unwrap();
        assert_eq!((b_north, b_south), (17, VALIDATE_CHUNK + 9));

        // Multiple invalid cells across chunks must report the lowest cell index.
        let mut bad_lats = lats.clone();
        bad_lats[VALIDATE_CHUNK * 2 + 1] = f32::NAN;
        bad_lats[VALIDATE_CHUNK + 11] = 91.0;
        let err = validate_and_poles(&bad_lats, &lons).unwrap_err();
        assert!(
            err.contains(&format!("at cell {}", VALIDATE_CHUNK + 11)),
            "unexpected error: {err}"
        );
        let dense_err = build_dense_bands(&bad_lats, &lons).unwrap_err();
        assert_eq!(dense_err, err);

        // Dense CSR wraparound across left (< radius), interior, and right (+ radius >= WIDTH) columns
        // across multiple rows must match the KD-tree bit-for-bit.
        let mut synth_lats = Vec::new();
        let mut synth_lons = Vec::new();
        // Cover rows 0..=4 (lats 90.0 down to 89.5) and mid-latitude rows around 45N so radius < WIDTH/2.
        // Instead of full global grid, test `build_dense_bands` + `fill_dense_rows_csr` on rows 359..=362 (~45N, radius = 3).
        for r in 358..=363 {
            let lat = (90.0 - r as f64 * SPACING) as f32;
            for c in (0..WIDTH).step_by(2) {
                let lon = (-180.0 + c as f64 * SPACING + 0.03) as f32;
                synth_lats.push(lat);
                synth_lons.push(lon);
            }
            // Add dateline boundary aliases at +180 and -180 to test tie-breaking & wraparound.
            synth_lats.push(lat);
            synth_lons.push(180.0);
            synth_lats.push(lat);
            synth_lons.push(-180.0);
        }
        let (_, _, mut band_cells, band_offsets) =
            build_dense_bands(&synth_lats, &synth_lons).unwrap();
        let longitudes: Vec<_> = (0..WIDTH)
            .map(|column| longitude_sin_cos(-180.0 + column as f64 * SPACING))
            .collect();
        // Check rows 359, 360, 361 via a temporary slice placed at their exact global row offset.
        let mut full_rows = vec![0u32; (HEIGHT - 2) * WIDTH];
        // Directly compare `consider_slice` / `fill_dense_rows_csr` on a full coarse-but-dense synthetic sphere:
        build_tree(&mut band_cells);
        for r in 359..=361 {
            let lat = 90.0 - r as f64 * SPACING;
            let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
            let row_slice = &mut full_rows[(r - 1) * WIDTH..r * WIDTH];
            for (j, &(sin_lon, cos_lon)) in longitudes.iter().enumerate() {
                row_slice[j] =
                    nearest_index(&band_cells, [cos_lat * cos_lon, cos_lat * sin_lon, sin_lat]);
            }
        }
        // Re-run CSR band search on those rows and verify bit-for-bit match against KD-tree.
        let (_, _, csr_cells, csr_offsets) = build_dense_bands(&synth_lats, &synth_lons).unwrap();
        assert_eq!(csr_offsets, band_offsets);
        for r in 359..=361 {
            let lat = 90.0 - r as f64 * SPACING;
            let (sin_lat, cos_lat) = lat.to_radians().sin_cos();
            let radius = (1.6 / cos_lat).ceil() as usize;
            assert!(2 * radius + 1 < WIDTH);
            let mut tx = [0.0_f64; WIDTH];
            let mut ty = [0.0_f64; WIDTH];
            for ((x, y), &(s, c)) in tx.iter_mut().zip(ty.iter_mut()).zip(&longitudes) {
                *x = cos_lat * c;
                *y = cos_lat * s;
            }
            let mut bd = [f64::INFINITY; WIDTH];
            let mut bi = [u32::MAX; WIDTH];
            for cell in &csr_cells[csr_offsets[r - 1]..csr_offsets[r + 2]] {
                let [cx, cy, cz] = cell.point;
                let dz = sin_lat - cz;
                let dz2 = dz * dz;
                let col = usize::from(cell.col);
                if col >= radius && col + radius < WIDTH {
                    consider_slice(
                        &mut bd[col - radius..col + radius + 1],
                        &mut bi[col - radius..col + radius + 1],
                        &tx[col - radius..col + radius + 1],
                        &ty[col - radius..col + radius + 1],
                        [cx, cy],
                        dz2,
                        cell.index,
                    );
                } else if col < radius {
                    let wrap_lo = WIDTH + col - radius;
                    let head_hi = col + radius + 1;
                    consider_slice(
                        &mut bd[wrap_lo..WIDTH],
                        &mut bi[wrap_lo..WIDTH],
                        &tx[wrap_lo..WIDTH],
                        &ty[wrap_lo..WIDTH],
                        [cx, cy],
                        dz2,
                        cell.index,
                    );
                    consider_slice(
                        &mut bd[..head_hi],
                        &mut bi[..head_hi],
                        &tx[..head_hi],
                        &ty[..head_hi],
                        [cx, cy],
                        dz2,
                        cell.index,
                    );
                } else {
                    let tail_lo = col - radius;
                    let wrap_hi = col + radius + 1 - WIDTH;
                    consider_slice(
                        &mut bd[tail_lo..WIDTH],
                        &mut bi[tail_lo..WIDTH],
                        &tx[tail_lo..WIDTH],
                        &ty[tail_lo..WIDTH],
                        [cx, cy],
                        dz2,
                        cell.index,
                    );
                    consider_slice(
                        &mut bd[..wrap_hi],
                        &mut bi[..wrap_hi],
                        &tx[..wrap_hi],
                        &ty[..wrap_hi],
                        [cx, cy],
                        dz2,
                        cell.index,
                    );
                }
            }
            assert_eq!(&bi[..], &full_rows[(r - 1) * WIDTH..r * WIDTH]);
        }

        // Dense-branch incomplete regional mesh falls back cleanly to in-place KD-tree
        // and matches the non-dense KD-tree path bit-for-bit.
        let mut reg_lats = Vec::with_capacity(256);
        let mut reg_lons = Vec::with_capacity(256);
        for r in 0..16 {
            for c in 0..16 {
                reg_lats.push(25.0 + r as f32 * 2.0);
                reg_lons.push(-125.0 + c as f32 * 3.5);
            }
        }
        let via_fallback = nearest_indices_with_threshold(&reg_lats, &reg_lons, 128).unwrap();
        let via_direct_tree = nearest_indices_with_threshold(&reg_lats, &reg_lons, 1024).unwrap();
        assert_eq!(via_fallback, via_direct_tree);
    }
}
