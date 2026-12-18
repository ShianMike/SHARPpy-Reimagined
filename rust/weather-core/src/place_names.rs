//! Bundled CONUS place index, boundary mask, and reverse-town lookup.

use flate2::read::GzDecoder;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::io::Read;
use std::sync::OnceLock;

const CONUS_PLACES_GZ: &[u8] = include_bytes!("../../../sharpmod/resources/conus-places.tsv.gz");
const CONUS_BOUNDS: (f64, f64, f64, f64) = (24.2, -125.0, 49.6, -66.4);
const AREA_PROXY_RADIUS_SCALE: f64 = 1.25;
const KM_PER_MILE: f64 = 1.609344;
const EARTH_RADIUS_KM: f64 = 6371.0088;
const BOUNDARY_PREFIX: &str = "@boundary\t";
const POINT_ON_SEGMENT_TOLERANCE: f64 = 1.0e-8;
const GRID_LAT_MIN: i32 = 24;
const GRID_LAT_MAX: i32 = 50;
const GRID_LON_MIN: i32 = -126;
const GRID_LON_MAX: i32 = -66;
const GRID_LAT_SPAN: usize = (GRID_LAT_MAX - GRID_LAT_MIN + 1) as usize;
const GRID_LON_SPAN: usize = (GRID_LON_MAX - GRID_LON_MIN + 1) as usize;

pub const MAJOR_CITIES: [(&str, f64, f64); 52] = [
    ("New York, New York", 40.71, -74.00),
    ("Los Angeles, California", 34.05, -118.24),
    ("Chicago, Illinois", 41.88, -87.63),
    ("Houston, Texas", 29.76, -95.37),
    ("Phoenix, Arizona", 33.45, -112.07),
    ("Philadelphia, Pennsylvania", 39.95, -75.17),
    ("San Antonio, Texas", 29.42, -98.49),
    ("San Diego, California", 32.72, -117.16),
    ("Dallas, Texas", 32.78, -96.80),
    ("Denver, Colorado", 39.74, -104.99),
    ("Seattle, Washington", 47.61, -122.33),
    ("Minneapolis, Minnesota", 44.98, -93.27),
    ("New Orleans, Louisiana", 29.95, -90.07),
    ("Atlanta, Georgia", 33.75, -84.39),
    ("Miami, Florida", 25.76, -80.19),
    ("Nashville, Tennessee", 36.16, -86.78),
    ("St. Louis, Missouri", 38.63, -90.20),
    ("Kansas City, Missouri", 39.10, -94.58),
    ("Indianapolis, Indiana", 39.77, -86.16),
    ("Columbus, Ohio", 39.96, -83.00),
    ("Pittsburgh, Pennsylvania", 40.44, -79.99),
    ("Baltimore, Maryland", 39.29, -76.61),
    ("Charlotte, North Carolina", 35.23, -80.84),
    ("Memphis, Tennessee", 35.15, -90.05),
    ("Milwaukee, Wisconsin", 43.04, -87.91),
    ("Detroit, Michigan", 42.33, -83.05),
    ("Cleveland, Ohio", 41.50, -81.69),
    ("Oklahoma City, Oklahoma", 35.47, -97.52),
    ("Albuquerque, New Mexico", 35.08, -106.65),
    ("Salt Lake City, Utah", 40.76, -111.89),
    ("Las Vegas, Nevada", 36.17, -115.14),
    ("Portland, Oregon", 45.52, -122.68),
    ("San Francisco, California", 37.77, -122.42),
    ("Sacramento, California", 38.58, -121.49),
    ("Tucson, Arizona", 32.22, -110.97),
    ("El Paso, Texas", 31.76, -106.49),
    ("Omaha, Nebraska", 41.26, -95.93),
    ("Little Rock, Arkansas", 34.75, -92.29),
    ("Birmingham, Alabama", 33.52, -86.80),
    ("Jacksonville, Florida", 30.33, -81.66),
    ("Tampa, Florida", 27.95, -82.46),
    ("Orlando, Florida", 28.54, -81.38),
    ("Richmond, Virginia", 37.54, -77.44),
    ("Washington, District of Columbia", 38.90, -77.04),
    ("Boston, Massachusetts", 42.36, -71.06),
    ("Buffalo, New York", 42.89, -78.88),
    ("Boise, Idaho", 43.62, -116.20),
    ("Billings, Montana", 45.78, -108.50),
    ("Fargo, North Dakota", 46.88, -96.79),
    ("Wichita, Kansas", 37.69, -97.34),
    ("Cheyenne, Wyoming", 41.14, -104.82),
    ("Spokane, Washington", 47.66, -117.43),
];

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct PlaceLabel {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub tier: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlaceKind {
    Place,
    Subdivision,
}

struct PlaceRecord {
    label_start: u32,
    label_len: u32,
    lat: f64,
    lon: f64,
    lat_rad: f64,
    cos_lat: f64,
    kind: PlaceKind,
    land_area_sqmi: f64,
    proxy_radius_km: f64,
    proxy_hav_bound: f64,
}

pub(crate) struct BoundaryPolygon {
    pub state: u8,
    /// West, east, south, north.
    pub bounds: [f64; 4],
    pub points: Vec<[f64; 2]>,
}

struct PlaceIndex {
    names: String,
    grid: Vec<Vec<PlaceRecord>>,
    overflow_cells: HashMap<(i32, i32), Vec<PlaceRecord>>,
    min_lat_cell: i32,
    max_lat_cell: i32,
    min_lon_cell: i32,
    max_lon_cell: i32,
    boundaries: Vec<BoundaryPolygon>,
    labels: Vec<PlaceLabel>,
}

impl PlaceIndex {
    #[inline]
    fn label_of(&self, record: &PlaceRecord) -> &str {
        let start = record.label_start as usize;
        &self.names[start..start + record.label_len as usize]
    }
    #[inline]
    fn grid_slot(lat_cell: i32, lon_cell: i32) -> Option<usize> {
        if (GRID_LAT_MIN..=GRID_LAT_MAX).contains(&lat_cell)
            && (GRID_LON_MIN..=GRID_LON_MAX).contains(&lon_cell)
        {
            let row = (lat_cell - GRID_LAT_MIN) as usize;
            let col = (lon_cell - GRID_LON_MIN) as usize;
            Some(row * GRID_LON_SPAN + col)
        } else {
            None
        }
    }

    #[inline]
    fn records_in(&self, lat_cell: i32, lon_cell: i32) -> &[PlaceRecord] {
        if let Some(slot) = Self::grid_slot(lat_cell, lon_cell) {
            &self.grid[slot]
        } else if let Some(records) = self.overflow_cells.get(&(lat_cell, lon_cell)) {
            records
        } else {
            &[]
        }
    }
}

fn index() -> &'static PlaceIndex {
    static INDEX: OnceLock<PlaceIndex> = OnceLock::new();
    INDEX.get_or_init(load_index)
}

#[inline]
fn distance_to_hav_bound(km: f64) -> f64 {
    let half_angle = km / (2.0 * EARTH_RADIUS_KM);
    if half_angle >= PI * 0.5 {
        return f64::INFINITY;
    }
    let s = half_angle.sin();
    // Small ULP margin keeps pruning strictly conservative against direct distance_km.
    (s * s) * (1.0 + 1e-12) + 1e-15
}

fn load_index() -> PlaceIndex {
    let mut decoder = GzDecoder::new(CONUS_PLACES_GZ);
    let mut raw = Vec::with_capacity(3 * 1024 * 1024);
    let _ = decoder.read_to_end(&mut raw);
    let text = String::from_utf8(raw)
        .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned());

    let mut names = String::with_capacity(1_500_000);
    let mut grid: Vec<Vec<PlaceRecord>> = (0..GRID_LAT_SPAN * GRID_LON_SPAN)
        .map(|_| Vec::new())
        .collect();
    let mut overflow_cells: HashMap<(i32, i32), Vec<PlaceRecord>> = HashMap::new();
    let mut min_lat_cell = i32::MAX;
    let mut max_lat_cell = i32::MIN;
    let mut min_lon_cell = i32::MAX;
    let mut max_lon_cell = i32::MIN;
    let mut boundaries: Vec<BoundaryPolygon> = Vec::with_capacity(864);

    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix(BOUNDARY_PREFIX) {
            if let Some((state, coords)) = rest.split_once('\t') {
                let Ok(state) = state.parse() else { continue };
                let mut points = Vec::new();
                let mut valid = true;
                for encoded in coords.split_whitespace() {
                    let Some((lon_text, lat_text)) = encoded.split_once(',') else {
                        valid = false;
                        break;
                    };
                    let (Ok(lon), Ok(lat)) = (lon_text.parse::<f64>(), lat_text.parse::<f64>())
                    else {
                        valid = false;
                        break;
                    };
                    if !lon.is_finite() || !lat.is_finite() {
                        valid = false;
                        break;
                    }
                    points.push([lon, lat]);
                }
                if valid && points.len() >= 4 {
                    let mut min_lat = f64::INFINITY;
                    let mut max_lat = f64::NEG_INFINITY;
                    let mut min_lon = f64::INFINITY;
                    let mut max_lon = f64::NEG_INFINITY;
                    for &[lon, lat] in &points {
                        min_lon = min_lon.min(lon);
                        max_lon = max_lon.max(lon);
                        min_lat = min_lat.min(lat);
                        max_lat = max_lat.max(lat);
                    }
                    boundaries.push(BoundaryPolygon {
                        state,
                        bounds: [min_lon, max_lon, min_lat, max_lat],
                        points,
                    });
                }
            }
            continue;
        }
        let mut fields = line.split('\t');
        let (Some(label), Some(lat_text), Some(lon_text), Some(kind_text), Some(_geoid)) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        let area_text = fields.next().unwrap_or("");
        let kind = match kind_text {
            "place" => PlaceKind::Place,
            "subdivision" => PlaceKind::Subdivision,
            _ => continue,
        };
        let (Ok(lat), Ok(lon)) = (lat_text.parse::<f64>(), lon_text.parse::<f64>()) else {
            continue;
        };
        let land_area_sqmi = if area_text.is_empty() {
            0.0
        } else if let Ok(area) = area_text.parse::<f64>() {
            area
        } else {
            continue;
        };
        if label.is_empty()
            || !lat.is_finite()
            || !lon.is_finite()
            || !land_area_sqmi.is_finite()
            || land_area_sqmi < 0.0
        {
            continue;
        }
        let lat_rad = lat.to_radians();
        let proxy_radius_km = area_proxy_radius_km(land_area_sqmi);
        let proxy_hav_bound = if proxy_radius_km > 0.0 {
            distance_to_hav_bound(proxy_radius_km)
        } else {
            0.0
        };
        let Ok(label_start) = u32::try_from(names.len()) else {
            continue;
        };
        let Ok(label_len) = u32::try_from(label.len()) else {
            continue;
        };
        names.push_str(label);
        let record = PlaceRecord {
            label_start,
            label_len,
            lat,
            lon,
            lat_rad,
            cos_lat: lat_rad.cos(),
            kind,
            land_area_sqmi,
            proxy_radius_km,
            proxy_hav_bound,
        };
        let lat_cell = lat.floor() as i32;
        let lon_cell = lon.floor() as i32;
        min_lat_cell = min_lat_cell.min(lat_cell);
        max_lat_cell = max_lat_cell.max(lat_cell);
        min_lon_cell = min_lon_cell.min(lon_cell);
        max_lon_cell = max_lon_cell.max(lon_cell);
        if let Some(slot) = PlaceIndex::grid_slot(lat_cell, lon_cell) {
            grid[slot].push(record);
        } else {
            overflow_cells
                .entry((lat_cell, lon_cell))
                .or_default()
                .push(record);
        }
    }

    type CellWinner<'a> = (f64, &'a str, f64, f64);
    fn collect_cell<'a>(
        lat_cell: i32,
        lon_cell: i32,
        names: &'a str,
        records: &[PlaceRecord],
        towns: &mut Vec<CellWinner<'a>>,
    ) {
        if records.is_empty() {
            return;
        }
        let mut best: [Option<CellWinner<'a>>; 16] = [None; 16];
        for record in records {
            if record.kind != PlaceKind::Place {
                continue;
            }
            let start = record.label_start as usize;
            let rec_label = &names[start..start + record.label_len as usize];
            let q_lat = (((record.lat - f64::from(lat_cell)) * 4.0).floor() as i32).clamp(0, 3);
            let q_lon = (((record.lon - f64::from(lon_cell)) * 4.0).floor() as i32).clamp(0, 3);
            let slot = (q_lat as usize) * 4 + (q_lon as usize);
            let replace = match best[slot] {
                None => true,
                Some((best_area, best_label, _, _)) => {
                    record
                        .land_area_sqmi
                        .total_cmp(&best_area)
                        .then_with(|| rec_label.cmp(best_label))
                        == Ordering::Greater
                }
            };
            if replace {
                best[slot] = Some((record.land_area_sqmi, rec_label, record.lat, record.lon));
            }
        }
        for winner in best.into_iter().flatten() {
            towns.push(winner);
        }
    }

    let mut towns: Vec<CellWinner<'_>> = Vec::with_capacity(8192);
    for row in 0..GRID_LAT_SPAN {
        let lat_cell = GRID_LAT_MIN + row as i32;
        for col in 0..GRID_LON_SPAN {
            let lon_cell = GRID_LON_MIN + col as i32;
            collect_cell(
                lat_cell,
                lon_cell,
                &names,
                &grid[row * GRID_LON_SPAN + col],
                &mut towns,
            );
        }
    }
    for (&(lat_cell, lon_cell), records) in &overflow_cells {
        collect_cell(lat_cell, lon_cell, &names, records, &mut towns);
    }

    towns.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));

    let mut labels = Vec::with_capacity(MAJOR_CITIES.len() + towns.len());
    for &(name, lat, lon) in &MAJOR_CITIES {
        labels.push(PlaceLabel {
            name: name.to_owned(),
            lat,
            lon,
            tier: 1,
        });
    }
    for (_, name, lat, lon) in towns {
        labels.push(PlaceLabel {
            name: name.to_owned(),
            lat,
            lon,
            tier: 2,
        });
    }
    PlaceIndex {
        names,
        grid,
        overflow_cells,
        min_lat_cell,
        max_lat_cell,
        min_lon_cell,
        max_lon_cell,
        boundaries,
        labels,
    }
}

/// Major US metros followed by the largest Census place per quarter-degree cell.
pub fn place_labels() -> &'static [PlaceLabel] {
    &index().labels
}

pub(crate) fn conus_state_boundaries() -> &'static [BoundaryPolygon] {
    &index().boundaries
}

pub fn place_labels_json() -> Result<String, String> {
    #[derive(serde::Serialize)]
    struct PlaceLabelsReply<'a> {
        places: &'a [PlaceLabel],
    }
    static CACHED_JSON: OnceLock<Result<String, String>> = OnceLock::new();
    CACHED_JSON
        .get_or_init(|| {
            serde_json::to_string(&PlaceLabelsReply {
                places: place_labels(),
            })
            .map_err(|error| error.to_string())
        })
        .clone()
}

#[inline]
fn point_on_segment(x: f64, y: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> bool {
    let tolerance = POINT_ON_SEGMENT_TOLERANCE;
    if y < y1.min(y2) - tolerance
        || y > y1.max(y2) + tolerance
        || x < x1.min(x2) - tolerance
        || x > x1.max(x2) + tolerance
    {
        return false;
    }
    let cross = (x - x1) * (y2 - y1) - (y - y1) * (x2 - x1);
    let scale = 1.0_f64.max((x2 - x1).abs()).max((y2 - y1).abs());
    cross.abs() <= tolerance * scale
}

fn point_in_polygon(lat: f64, lon: f64, points: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let mut previous = *points.last().expect("nonempty boundary ring");
    for &current in points {
        let [x1, y1] = previous;
        let [x2, y2] = current;
        if point_on_segment(lon, lat, x1, y1, x2, y2) {
            return true;
        }
        if (y1 > lat) != (y2 > lat) {
            let crossing = x1 + (lat - y1) * (x2 - x1) / (y2 - y1);
            if lon < crossing {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

/// Return whether a coordinate is inside the lower 48 US states or D.C.
pub fn is_conus_point(lat: f64, lon: f64) -> bool {
    if !lat.is_finite() || !lon.is_finite() {
        return false;
    }
    let (south, west, north, east) = CONUS_BOUNDS;
    if !(south..=north).contains(&lat) || !(west..=east).contains(&lon) {
        return false;
    }
    conus_state_boundaries().iter().any(|poly| {
        let [west, east, south, north] = poly.bounds;
        (south..=north).contains(&lat)
            && (west..=east).contains(&lon)
            && point_in_polygon(lat, lon, &poly.points)
    })
}

fn area_proxy_radius_km(land_area_sqmi: f64) -> f64 {
    if !land_area_sqmi.is_finite() || land_area_sqmi <= 0.0 {
        return 0.0;
    }
    (land_area_sqmi / PI).sqrt() * KM_PER_MILE * AREA_PROXY_RADIUS_SCALE
}

/// Return the nearest bundled Census place for a CONUS coordinate.
pub fn offline_conus_town_name(lat: f64, lon: f64, max_distance_km: f64) -> String {
    if !lat.is_finite() || !lon.is_finite() || !max_distance_km.is_finite() {
        return String::new();
    }
    let limit = max_distance_km.max(1.0);
    if !is_conus_point(lat, lon) {
        return String::new();
    }
    let lat_delta = limit / 110.5 + 0.1;
    let lat1r = lat.to_radians();
    let cos_lat1 = lat1r.cos();
    let lon_scale = cos_lat1.max(0.35);
    let lon_delta = limit / (111.0 * lon_scale) + 0.1;
    let idx = index();

    let mut best: Option<(f64, u8, &str)> = None;
    let mut best_hav_bound = distance_to_hav_bound(limit);
    let mut containing_best: Option<(u8, f64, f64, &str)> = None;
    let lat_start = ((lat - lat_delta).floor() as i32).max(idx.min_lat_cell);
    let lat_end = ((lat + lat_delta).floor() as i32).min(idx.max_lat_cell);
    let lon_start = ((lon - lon_delta).floor() as i32).max(idx.min_lon_cell);
    let lon_end = ((lon + lon_delta).floor() as i32).min(idx.max_lon_cell);

    for lat_cell in lat_start..=lat_end {
        for lon_cell in lon_start..=lon_end {
            let records = idx.records_in(lat_cell, lon_cell);
            for record in records {
                let s_lat = ((record.lat_rad - lat1r) * 0.5).sin();
                let s_lat2 = s_lat * s_lat;
                let may_contain = record.proxy_radius_km > 0.0 && s_lat2 <= record.proxy_hav_bound;
                if s_lat2 > best_hav_bound && !may_contain {
                    continue;
                }
                let s_lon = ((record.lon - lon).to_radians() * 0.5).sin();
                let hav = s_lat2 + cos_lat1 * record.cos_lat * (s_lon * s_lon);
                let in_proxy = record.proxy_radius_km > 0.0 && hav <= record.proxy_hav_bound;
                if hav > best_hav_bound && !in_proxy {
                    continue;
                }
                let distance = EARTH_RADIUS_KM * 2.0 * hav.clamp(0.0, 1.0).sqrt().asin();
                let kind_rank = match record.kind {
                    PlaceKind::Place => 0_u8,
                    PlaceKind::Subdivision => 1_u8,
                };
                let rec_label = idx.label_of(record);
                if distance <= limit {
                    let replace_best = match best {
                        None => true,
                        Some((b_dist, b_rank, b_label)) => {
                            distance
                                .total_cmp(&b_dist)
                                .then_with(|| kind_rank.cmp(&b_rank))
                                .then_with(|| rec_label.cmp(b_label))
                                == Ordering::Less
                        }
                    };
                    if replace_best {
                        best = Some((distance, kind_rank, rec_label));
                        best_hav_bound = hav * (1.0 + 1e-12) + 1e-15;
                    }
                }
                if record.proxy_radius_km > 0.0 && distance <= record.proxy_radius_km {
                    let replace_cont = match containing_best {
                        None => true,
                        Some((c_rank, c_dist, c_area, c_label)) => {
                            kind_rank
                                .cmp(&c_rank)
                                .then_with(|| distance.total_cmp(&c_dist))
                                .then_with(|| record.land_area_sqmi.total_cmp(&c_area))
                                .then_with(|| rec_label.cmp(c_label))
                                == Ordering::Less
                        }
                    };
                    if replace_cont {
                        containing_best =
                            Some((kind_rank, distance, record.land_area_sqmi, rec_label));
                    }
                }
            }
        }
    }
    if let Some((_, _, _, label)) = containing_best {
        return label.to_owned();
    }
    match best {
        Some((distance, _, label)) if distance <= limit => label.to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn reference_distance_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
        let lat1r = lat1.to_radians();
        let lat2r = lat2.to_radians();
        let dlat = lat2r - lat1r;
        let dlon = (lon2 - lon1).to_radians();
        let hav =
            (dlat * 0.5).sin().powi(2) + lat1r.cos() * lat2r.cos() * (dlon * 0.5).sin().powi(2);
        EARTH_RADIUS_KM * 2.0 * hav.clamp(0.0, 1.0).sqrt().asin()
    }

    fn reference_offline_conus_town_name(lat: f64, lon: f64, max_distance_km: f64) -> String {
        if !lat.is_finite() || !lon.is_finite() || !max_distance_km.is_finite() {
            return String::new();
        }
        let limit = max_distance_km.max(1.0);
        if !is_conus_point(lat, lon) {
            return String::new();
        }
        let lat_delta = limit / 110.5 + 0.1;
        let lon_scale = lat.to_radians().cos().max(0.35);
        let lon_delta = limit / (111.0 * lon_scale) + 0.1;
        let idx = index();
        let mut best: Option<(f64, u8, &str)> = None;
        let mut containing_best: Option<(u8, f64, f64, &str)> = None;
        for lat_cell in (lat - lat_delta).floor() as i32..=(lat + lat_delta).floor() as i32 {
            for lon_cell in (lon - lon_delta).floor() as i32..=(lon + lon_delta).floor() as i32 {
                for record in idx.records_in(lat_cell, lon_cell) {
                    let distance = reference_distance_km(lat, lon, record.lat, record.lon);
                    let kind_rank = match record.kind {
                        PlaceKind::Place => 0_u8,
                        PlaceKind::Subdivision => 1_u8,
                    };
                    let rec_label = idx.label_of(record);
                    if best.is_none_or(|(b_dist, b_rank, b_label)| {
                        distance
                            .total_cmp(&b_dist)
                            .then_with(|| kind_rank.cmp(&b_rank))
                            .then_with(|| rec_label.cmp(b_label))
                            == Ordering::Less
                    }) {
                        best = Some((distance, kind_rank, rec_label));
                    }
                    let proxy = area_proxy_radius_km(record.land_area_sqmi);
                    if proxy > 0.0
                        && distance <= proxy
                        && containing_best.is_none_or(|(c_rank, c_dist, c_area, c_label)| {
                            kind_rank
                                .cmp(&c_rank)
                                .then_with(|| distance.total_cmp(&c_dist))
                                .then_with(|| record.land_area_sqmi.total_cmp(&c_area))
                                .then_with(|| rec_label.cmp(c_label))
                                == Ordering::Less
                        })
                    {
                        containing_best =
                            Some((kind_rank, distance, record.land_area_sqmi, rec_label));
                    }
                }
            }
        }
        if let Some((_, _, _, label)) = containing_best {
            return label.to_owned();
        }
        match best {
            Some((distance, _, label)) if distance <= limit => label.to_owned(),
            _ => String::new(),
        }
    }

    #[test]
    fn bundled_conus_index_matches_metadata_counts_and_labels() {
        let idx = index();
        let record_count: usize = idx.grid.iter().map(Vec::len).sum::<usize>()
            + idx.overflow_cells.values().map(Vec::len).sum::<usize>();
        assert_eq!(record_count, 52_818);
        assert_eq!(idx.boundaries.len(), 831);
        let labels = place_labels();
        let tier1: Vec<&str> = labels
            .iter()
            .filter(|p| p.tier == 1)
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(tier1.len(), MAJOR_CITIES.len());
        assert_eq!(tier1[0], "New York, New York");
        let towns: Vec<&PlaceLabel> = labels.iter().filter(|p| p.tier == 2).collect();
        assert!(towns.len() > 1000);
        let mut seen = HashSet::new();
        for town in towns {
            let whole_lat = town.lat.floor() as i32;
            let q_lat = (((town.lat - f64::from(whole_lat)) * 4.0) as i32).min(3);
            let whole_lon = town.lon.floor() as i32;
            let q_lon = (((town.lon - f64::from(whole_lon)) * 4.0) as i32).min(3);
            assert!(seen.insert((whole_lat, q_lat, whole_lon, q_lon)));
        }
    }

    #[test]
    fn conus_mask_and_area_proxy_lookup_match_reference_points() {
        for (lat, lon) in [
            (47.6062, -122.3321),
            (25.7617, -80.1918),
            (25.9017, -97.4975),
            (42.3314, -83.0458),
            (45.76, -91.60),
        ] {
            assert!(is_conus_point(lat, lon));
        }
        for (lat, lon) in [
            (43.6532, -79.3832),
            (32.5149, -117.0382),
            (27.0, -90.0),
            (35.0, -70.0),
        ] {
            assert!(!is_conus_point(lat, lon));
            assert_eq!(offline_conus_town_name(lat, lon, 200.0), "");
        }
        assert_eq!(
            offline_conus_town_name(39.7392, -104.9903, 200.0),
            "Denver, Colorado"
        );
        assert_eq!(
            offline_conus_town_name(39.703052, -104.936157, 200.0),
            "Glendale, Colorado"
        );
        assert_eq!(
            offline_conus_town_name(45.76, -91.60, 200.0),
            "Town of Birchwood, Wisconsin"
        );
        assert_eq!(
            offline_conus_town_name(38.5, -100.5, 200.0),
            "Dighton Township, Kansas"
        );
    }

    #[test]
    fn pruned_town_lookup_and_cached_json_match_reference_across_conus_grid() {
        for lat_step in 0..16 {
            for lon_step in 0..24 {
                let lat = 26.0 + f64::from(lat_step) * 1.45;
                let lon = -123.5 + f64::from(lon_step) * 2.35;
                for max_km in [1.0, 25.0, 200.0] {
                    assert_eq!(
                        offline_conus_town_name(lat, lon, max_km),
                        reference_offline_conus_town_name(lat, lon, max_km),
                        "mismatch at ({lat}, {lon}, {max_km})"
                    );
                }
            }
        }
        let first = place_labels_json().expect("first json");
        let second = place_labels_json().expect("cached json");
        assert_eq!(first, second);
        assert!(first.starts_with("{\"places\":["));
        // Huge radius clamps to index cell bounds without hanging and matches 200 km result.
        assert_eq!(
            offline_conus_town_name(39.7392, -104.9903, 50_000.0),
            "Denver, Colorado"
        );
    }
}
