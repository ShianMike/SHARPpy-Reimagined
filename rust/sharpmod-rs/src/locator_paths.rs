//! Locator line projection and reuse of immutable Qt paths across paint passes.

use std::collections::VecDeque;

use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyDict, PyTuple},
};

const MAX_ENTRIES: usize = 32;
const MAX_POINTS: usize = 262_144;

#[derive(Clone, Copy, PartialEq)]
struct Projection {
    rect: [f64; 4],
    bounds: [f64; 4],
}

#[derive(Clone, Copy)]
struct PreparedProjection {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    west: f64,
    north: f64,
    span_x: f64,
    span_y: f64,
}

impl Projection {
    fn validate(self) -> Result<Self, &'static str> {
        if !self.rect.into_iter().chain(self.bounds).all(f64::is_finite)
            || self.bounds[0] >= self.bounds[2]
            || self.bounds[1] >= self.bounds[3]
        {
            return Err("locator requires finite geometry and increasing bounds");
        }
        Ok(self)
    }

    fn prepare(self) -> PreparedProjection {
        let [left, top, width, height] = self.rect;
        let [west, south, east, north] = self.bounds;
        PreparedProjection {
            left,
            top,
            width,
            height,
            west,
            north,
            span_x: east - west,
            span_y: north - south,
        }
    }

    #[cfg(test)]
    fn point(self, lon: f64, lat: f64) -> (f64, f64) {
        self.prepare().point(lon, lat)
    }
}

impl PreparedProjection {
    #[inline(always)]
    fn point(self, lon: f64, lat: f64) -> (f64, f64) {
        (
            self.left + (lon - self.west) / self.span_x * self.width,
            self.top + (self.north - lat) / self.span_y * self.height,
        )
    }
}

struct Entry {
    projection: Projection,
    lines_exact: bool,
    lines_len: usize,
    lines: Py<PyTuple>,
    constructor: Py<PyAny>,
    paths: Vec<Py<PyAny>>,
    points: usize,
}

#[pyclass]
#[derive(Default)]
struct LocatorPaths {
    entries: VecDeque<Entry>,
    points: usize,
}

#[inline(always)]
fn extract_lon_lat(item: &Bound<'_, PyAny>) -> PyResult<(f64, f64)> {
    if let Ok(pair) = item.cast_exact::<PyTuple>() {
        if pair.len() == 2 {
            let a = pair.get_item(0)?;
            let b = pair.get_item(1)?;
            if let (Ok(fa), Ok(fb)) = (
                a.cast_exact::<pyo3::types::PyFloat>(),
                b.cast_exact::<pyo3::types::PyFloat>(),
            ) {
                return Ok((fa.value(), fb.value()));
            }
        }
    }
    item.extract::<(f64, f64)>()
}

pub(crate) fn normalize_location_label(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(140));
    let mut chars_written = 0_usize;
    for word in raw.split_whitespace() {
        if chars_written > 0 {
            out.push(' ');
            chars_written += 1;
        }
        let remaining = 140 - chars_written;
        if remaining == 0 {
            break;
        }
        if word.is_ascii() {
            let take = word.len().min(remaining);
            out.push_str(&word[..take]);
            chars_written += take;
        } else {
            for ch in word.chars().take(remaining) {
                out.push(ch);
                chars_written += 1;
            }
        }
        if chars_written >= 140 {
            break;
        }
    }
    out
}

#[pyfunction(pass_module)]
#[allow(clippy::too_many_arguments)] // Keep the existing locator painter boundary.
fn draw_locator_lines(
    module: &Bound<'_, PyModule>,
    painter: &Bound<'_, PyAny>,
    lines: &Bound<'_, PyTuple>,
    color: &str,
    width: f64,
    rect: &Bound<'_, PyAny>,
    bounds: [f64; 4],
    qtcore: &Bound<'_, PyAny>,
    qtgui: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let py = module.py();
    let projection = Projection {
        rect: [
            rect.call_method0(pyo3::intern!(py, "left"))?.extract()?,
            rect.call_method0(pyo3::intern!(py, "top"))?.extract()?,
            rect.call_method0(pyo3::intern!(py, "width"))?.extract()?,
            rect.call_method0(pyo3::intern!(py, "height"))?.extract()?,
        ],
        bounds,
    }
    .validate()
    .map_err(PyValueError::new_err)?;
    let qpen = qtgui.getattr(pyo3::intern!(py, "QPen"))?;
    let qcolor = qtgui
        .getattr(pyo3::intern!(py, "QColor"))?
        .call1((color,))?;
    let pen = qpen.call1((qcolor, width))?;
    pen.call_method1(pyo3::intern!(py, "setCosmetic"), (true,))?;
    painter.call_method1(pyo3::intern!(py, "setPen"), (pen,))?;
    let no_brush = qtcore
        .getattr(pyo3::intern!(py, "Qt"))?
        .getattr(pyo3::intern!(py, "NoBrush"))?;
    painter.call_method1(pyo3::intern!(py, "setBrush"), (no_brush,))?;
    let constructor = qtgui.getattr(pyo3::intern!(py, "QPainterPath"))?;
    let owner = module.getattr(pyo3::intern!(py, "_locator_paths"))?;
    let mut cache = owner.cast::<LocatorPaths>()?.borrow_mut();
    let lines_exact = lines.cast_exact::<PyTuple>().is_ok();
    let lines_len = lines.len();
    let mut hit = None;
    for (index, entry) in cache.entries.iter().enumerate() {
        if entry.projection == projection && entry.constructor.bind(py).is(&constructor) {
            let cached_lines = entry.lines.bind(py);
            let matches = if lines_exact && entry.lines_exact {
                entry.lines_len == lines_len
                    && (cached_lines.is(lines) || cached_lines.eq(lines)?)
            } else {
                cached_lines.eq(lines)?
            };
            if matches {
                hit = Some(index);
                break;
            }
        }
    }
    let entry = if let Some(index) = hit {
        let entry = cache.entries.remove(index).unwrap();
        cache.points -= entry.points;
        entry
    } else {
        let prepared = projection.prepare();
        let move_to_name = pyo3::intern!(py, "moveTo");
        let line_to_name = pyo3::intern!(py, "lineTo");
        let mut paths = Vec::with_capacity(lines_len);
        let mut points = 0;
        for line in lines.iter() {
            let path = constructor.call0()?;
            if let Ok(tuple_pts) = line.cast_exact::<PyTuple>() {
                for (index, point) in tuple_pts.iter().enumerate() {
                    let (lon, lat) = extract_lon_lat(&point)?;
                    let position = prepared.point(lon, lat);
                    if index == 0 {
                        path.call_method1(move_to_name, position)?;
                    } else {
                        path.call_method1(line_to_name, position)?;
                    }
                    points += 1;
                }
            } else if let Ok(list_pts) = line.cast_exact::<pyo3::types::PyList>() {
                let mut index = 0;
                while index < list_pts.len() {
                    let point = list_pts.get_item(index)?;
                    let (lon, lat) = extract_lon_lat(&point)?;
                    let position = prepared.point(lon, lat);
                    if index == 0 {
                        path.call_method1(move_to_name, position)?;
                    } else {
                        path.call_method1(line_to_name, position)?;
                    }
                    points += 1;
                    index += 1;
                }
            } else {
                for (index, point) in line.try_iter()?.enumerate() {
                    let point = point?;
                    let (lon, lat) = extract_lon_lat(&point)?;
                    let position = prepared.point(lon, lat);
                    if index == 0 {
                        path.call_method1(move_to_name, position)?;
                    } else {
                        path.call_method1(line_to_name, position)?;
                    }
                    points += 1;
                }
            }
            paths.push(path.unbind());
        }
        Entry {
            projection,
            lines_exact,
            lines_len,
            lines: lines.clone().unbind(),
            constructor: constructor.unbind(),
            paths,
            points,
        }
    };
    let draw = painter.getattr(pyo3::intern!(py, "drawPath"))?;
    for path in &entry.paths {
        draw.call1((path.bind(py),))?;
    }
    if entry.points <= MAX_POINTS {
        while cache.entries.len() >= MAX_ENTRIES || cache.points + entry.points > MAX_POINTS {
            let oldest = cache.entries.pop_front().unwrap();
            cache.points -= oldest.points;
        }
        cache.points += entry.points;
        cache.entries.push_back(entry);
    }
    Ok(())
}

/// Normalized hodograph inset bounds for composing a captured map into a PNG.
/// Keep this tied to the native widget geometry instead of a fixed image offset.
#[pyfunction]
fn sounding_locator_bounds<'py>(
    py: Python<'py>,
    sw: &Bound<'py, PyAny>,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let hodo = sw.getattr(pyo3::intern!(py, "hodo"))?;
    let point = PyModule::import(py, "qtpy.QtCore")?
        .getattr(pyo3::intern!(py, "QPoint"))?
        .call1((0, 0))?;
    let origin = hodo.call_method1(pyo3::intern!(py, "mapTo"), (sw, point))?;
    let width_name = pyo3::intern!(py, "width");
    let height_name = pyo3::intern!(py, "height");
    let root_width: f64 = sw.call_method0(width_name)?.extract()?;
    let root_height: f64 = sw.call_method0(height_name)?.extract()?;
    let left: f64 = origin.call_method0(pyo3::intern!(py, "x"))?.extract()?;
    let top: f64 = origin.call_method0(pyo3::intern!(py, "y"))?.extract()?;
    let width: f64 = hodo.call_method0(width_name)?.extract()?;
    let height: f64 = hodo.call_method0(height_name)?.extract()?;
    let frame_left: f64 = hodo.getattr(pyo3::intern!(py, "tlx"))?.extract()?;
    let frame_top: f64 = hodo.getattr(pyo3::intern!(py, "tly"))?.extract()?;
    let Some(inset) = inset_bounds(
        [left, top, width, height],
        [frame_left, frame_top],
        [root_width, root_height],
    ) else {
        return Ok(None);
    };
    let result = PyDict::new(py);
    for (key, value) in [
        pyo3::intern!(py, "left"),
        pyo3::intern!(py, "top"),
        pyo3::intern!(py, "right"),
        pyo3::intern!(py, "bottom"),
    ]
    .into_iter()
    .zip(inset)
    {
        result.set_item(key, value)?;
    }
    // The renderer has already resolved the collection's place name.
    let metadata = hodo
        .getattr(pyo3::intern!(py, "prof_collections"))?
        .get_item(hodo.getattr(pyo3::intern!(py, "pc_idx"))?)?
        .getattr(pyo3::intern!(py, "_meta"))?
        .cast_into::<PyDict>()?;
    if let Some(location) = metadata.get_item(pyo3::intern!(py, "loc"))? {
        let model = metadata
            .get_item(pyo3::intern!(py, "model"))?
            .unwrap_or_else(|| py.None().into_bound(py));
        let needs_town = PyModule::import(py, "sharpmod.maps.place_names")?
            .call_method1(pyo3::intern!(py, "needs_town_name"), (&location, model))?
            .is_truthy()?;
        if !needs_town {
            let loc_str = location.str()?;
            let raw = loc_str.to_str()?;
            result.set_item(pyo3::intern!(py, "location"), normalize_location_label(raw))?;
        }
    }
    Ok(Some(result))
}

fn inset_bounds(hodo: [f64; 4], frame: [f64; 2], root: [f64; 2]) -> Option<[f64; 4]> {
    let [left, top, width, height] = hodo;
    let [root_width, root_height] = root;
    if !hodo
        .into_iter()
        .chain(frame)
        .chain(root)
        .all(f64::is_finite)
        || left < 0.
        || top < 0.
        || root_width <= 0.
        || root_height <= 0.
        || left + width > root_width
        || top + height > root_height
    {
        return None;
    }
    let [x1, y1, x2, y2] = captured_inset_rect([width, height], frame)?;
    Some([
        (left + x1) / root_width,
        (top + y1) / root_height,
        (left + x2) / root_width,
        (top + y2) / root_height,
    ])
}

pub(crate) fn captured_inset_rect([width, height]: [f64; 2], frame: [f64; 2]) -> Option<[f64; 4]> {
    let [left, top] = frame.map(|offset| offset + 1.);
    if left < 0. || top < 0. {
        return None;
    }
    // Anchor the captured map in the hodograph's framed corner at logical density.
    let inset_width = (width * 0.29).clamp(150., 250.).min(width - left - 8.);
    let inset_height = ((inset_width * 0.64).max(96.) * 1.2).min(height - top - 8.);
    if inset_width < 110. || inset_height < 72. {
        return None;
    }
    Some([left, top, left + inset_width, top + inset_height])
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add(
        "_locator_paths",
        Py::new(module.py(), LocatorPaths::default())?,
    )?;
    module.add_function(wrap_pyfunction!(draw_locator_lines, module)?)?;
    module.add_function(wrap_pyfunction!(sounding_locator_bounds, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{inset_bounds, normalize_location_label, Projection};
    use pyo3::prelude::*;

    #[test]
    fn coordinates_keep_pixel_centers_and_wrapped_longitudes() {
        let projection = Projection {
            rect: [5.5, 7.25, 240., 150.],
            bounds: [170., -20., 190., 40.],
        }
        .validate()
        .unwrap();
        assert_eq!(projection.point(170., 40.), (5.5, 7.25));
        assert_eq!(projection.point(190., -20.), (245.5, 157.25));
        assert_eq!(projection.point(180., 10.), (125.5, 82.25));
        // Paths remain unclipped; the caller's painter owns the clipping region.
        assert_eq!(projection.point(160., 70.), (-114.5, -67.75));
    }

    #[test]
    fn degenerate_or_nonfinite_geometry_is_rejected() {
        let valid = Projection {
            rect: [0., 0., 100., 100.],
            bounds: [-180., -90., 180., 90.],
        };
        for bounds in [[0., 0., 0., 1.], [0., 1., 1., 0.], [f64::NAN, 0., 1., 1.]] {
            assert!(Projection { bounds, ..valid }.validate().is_err());
        }
        assert!(Projection {
            rect: [0., 0., f64::INFINITY, 100.],
            ..valid
        }
        .validate()
        .is_err());
    }

    #[test]
    fn inset_tracks_the_hodograph_instead_of_output_density() {
        let bounds = inset_bounds([1100., 20., 800., 600.], [0., 0.], [2000., 1400.]).unwrap();
        for (actual, expected) in
            bounds
                .into_iter()
                .zip([1101. / 2000., 21. / 1400., 1333. / 2000., 199.176 / 1400.])
        {
            assert!((actual - expected).abs() < 1e-12);
        }
        let resized = inset_bounds([2200., 40., 1600., 1200.], [0., 0.], [4000., 2800.]).unwrap();
        assert!((resized[0] - bounds[0]).abs() < 0.001);
        assert!(resized[2] < 1. && resized[3] < 1.);
    }

    #[test]
    fn inset_rejects_missing_or_out_of_frame_hodographs() {
        assert!(inset_bounds([0., 0., 100., 50.], [0., 0.], [200., 200.]).is_none());
        assert!(inset_bounds([150., 0., 200., 100.], [0., 0.], [200., 200.]).is_none());
        assert!(inset_bounds([f64::NAN, 0., 200., 100.], [0., 0.], [400., 400.]).is_none());
    }

    #[test]
    fn locator_projection_dispatch_and_label_normalization_parity() {
        fn ref_point(rect: [f64; 4], bounds: [f64; 4], lon: f64, lat: f64) -> (f64, f64) {
            let [left, top, width, height] = rect;
            let [west, south, east, north] = bounds;
            (
                left + (lon - west) / (east - west) * width,
                top + (north - lat) / (north - south) * height,
            )
        }

        fn ref_normalize_label(raw: &str) -> String {
            raw.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(140)
                .collect::<String>()
        }

        let proj = Projection {
            rect: [-0.0, 7.25, 240.5, 150.125],
            bounds: [-105.75, 29.125, -88.375, 43.875],
        }
        .validate()
        .unwrap();
        let prep = proj.prepare();
        let coords = [
            (-0.0, 0.0),
            (0.0, -0.0),
            (-105.75, 43.875),
            (-88.375, 29.125),
            (f64::NAN, 35.0),
            (f64::INFINITY, f64::NEG_INFINITY),
            (-97.123456789, 35.987654321),
        ];
        for &(lon, lat) in &coords {
            let (rx, ry) = ref_point(proj.rect, proj.bounds, lon, lat);
            let (ox, oy) = prep.point(lon, lat);
            assert_eq!(rx.to_bits(), ox.to_bits());
            assert_eq!(ry.to_bits(), oy.to_bits());
        }

        let word_139 = "A".repeat(139);
        let unicode_long = "München\u{00A0}\u{2003}Flughafen   ".repeat(12);
        for label in [
            "",
            "   \t\n\u{00A0}\u{2003}  ",
            "Norman, OK",
            &format!("  {word_139}   TailWord "),
            &format!("  {}   Tail", "ä".repeat(139)),
            &format!("  {}   Tail", "ä".repeat(140)),
            &unicode_long,
        ] {
            assert_eq!(normalize_location_label(label), ref_normalize_label(label));
        }

        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let ext = PyModule::new(py, "_locator_test_mod")?;
            super::register(&ext)?;
            let mock = PyModule::from_code(
                py,
                c"
class QColor:
    def __init__(self, c): self.c = c
class QPen:
    def __init__(self, c, w): self.c, self.w, self.cosmetic = c, w, False
    def setCosmetic(self, flag): self.cosmetic = flag
class Qt:
    NoBrush = 'NoBrush'
class QPainterPath:
    created = 0
    def __init__(self):
        QPainterPath.created += 1
        self.ops = []
    def moveTo(self, x, y): self.ops.append(('M', x, y))
    def lineTo(self, x, y): self.ops.append(('L', x, y))
class Painter:
    def __init__(self): self.drawn = []
    def setPen(self, pen): self.pen = pen
    def setBrush(self, brush): self.brush = brush
    def drawPath(self, path): self.drawn.append(list(path.ops))
class Rect:
    def left(self): return 5.5
    def top(self): return 7.25
    def width(self): return 240.0
    def height(self): return 150.0
class MutatingFloat:
    def __init__(self, lst, val, extra):
        self.lst, self.val, self.extra, self.done = lst, val, extra, False
    def __float__(self):
        if not self.done:
            self.done = True
            self.lst.append(self.extra)
        return self.val
class SubTuple(tuple):
    def __eq__(self, other):
        return isinstance(other, SubTuple) and len(other) == 2
class MissingColor:
    QPen = QPen
",
                c"mock_qt.py",
                c"mock_qt",
            )?;
            let painter = mock.getattr("Painter")?.call0()?;
            let rect = mock.getattr("Rect")?.call0()?;
            let mut_list = pyo3::types::PyList::empty(py);
            let mfloat = mock.getattr("MutatingFloat")?.call1((
                &mut_list,
                -97.5_f64,
                pyo3::types::PyTuple::new(py, [-95.0_f64, 37.0])?,
            ))?;
            mut_list.append(pyo3::types::PyTuple::new(
                py,
                [mfloat.into_any(), 35.2_f64.into_pyobject(py)?.into_any()],
            )?)?;
            let gen = py.eval(c"((-96.5 + i * 0.5, 34.0) for i in range(2))", None, None)?;
            let lines = pyo3::types::PyTuple::new(
                py,
                [
                    pyo3::types::PyTuple::empty(py).into_any(),
                    pyo3::types::PyTuple::new(
                        py,
                        [pyo3::types::PyTuple::new(py, [-97.5_f64, 35.2])?],
                    )?
                    .into_any(),
                    mut_list.into_any(),
                    gen.into_any(),
                ],
            )?;
            ext.call_method1(
                "draw_locator_lines",
                (
                    &painter,
                    &lines,
                    "#ffffff",
                    1.0_f64,
                    &rect,
                    [-100.0, 30.0, -90.0, 40.0],
                    &mock,
                    &mock,
                ),
            )?;
            let drawn: Vec<Vec<(String, f64, f64)>> = painter.getattr("drawn")?.extract()?;
            assert_eq!(
                mock.getattr("QPainterPath")?
                    .getattr("created")?
                    .extract::<usize>()?,
                4
            );
            assert_eq!(drawn.len(), 4);
            assert!(drawn[0].is_empty());
            assert_eq!(drawn[1].len(), 1);
            assert_eq!(drawn[1][0].0, "M");
            assert_eq!(drawn[2].len(), 2);
            assert_eq!(drawn[2][1].0, "L");
            let (ex, ey) = ref_point(
                [5.5, 7.25, 240.0, 150.0],
                [-100.0, 30.0, -90.0, 40.0],
                -95.0,
                37.0,
            );
            assert_eq!(drawn[2][1].1.to_bits(), ex.to_bits());
            assert_eq!(drawn[2][1].2.to_bits(), ey.to_bits());
            assert_eq!(drawn[3].len(), 2);

            // Cache hit via exact PyTuple equality + SubTuple fallback check
            ext.call_method1(
                "draw_locator_lines",
                (
                    &painter,
                    &lines,
                    "#ffffff",
                    1.0_f64,
                    &rect,
                    [-100.0, 30.0, -90.0, 40.0],
                    &mock,
                    &mock,
                ),
            )?;
            let drawn_hit: Vec<Vec<(String, f64, f64)>> = painter.getattr("drawn")?.extract()?;
            assert_eq!(
                mock.getattr("QPainterPath")?
                    .getattr("created")?
                    .extract::<usize>()?,
                4
            );
            assert_eq!(drawn_hit.len(), 8);
            assert_eq!(drawn_hit[7].len(), 2);
            assert_eq!(drawn_hit[7], drawn_hit[3]);

            let pt1 = pyo3::types::PyTuple::new(py, [-97.0_f64, 35.0])?;
            let poly1 = pyo3::types::PyTuple::new(py, [&pt1])?;
            let sub_in_1 = pyo3::types::PyTuple::new(py, [&poly1])?;
            let sub_lines = mock.getattr("SubTuple")?.call1((&sub_in_1,))?;
            ext.call_method1(
                "draw_locator_lines",
                (
                    &painter,
                    &sub_lines,
                    "#ffffff",
                    1.0_f64,
                    &rect,
                    [-100.0, 30.0, -90.0, 40.0],
                    &mock,
                    &mock,
                ),
            )?;
            assert_eq!(
                mock.getattr("QPainterPath")?
                    .getattr("created")?
                    .extract::<usize>()?,
                5
            );
            assert_eq!(painter.getattr("drawn")?.len()?, 9);

            let pt2 = pyo3::types::PyTuple::new(py, [-96.0_f64, 36.0])?;
            let poly2 = pyo3::types::PyTuple::new(py, [&pt2])?;
            let sub_in_2 = pyo3::types::PyTuple::new(py, [&poly1, &poly2])?;
            let sub_lines_2 = mock.getattr("SubTuple")?.call1((&sub_in_2,))?;
            ext.call_method1(
                "draw_locator_lines",
                (
                    &painter,
                    &sub_lines_2,
                    "#ffffff",
                    1.0_f64,
                    &rect,
                    [-100.0, 30.0, -90.0, 40.0],
                    &mock,
                    &mock,
                ),
            )?;
            assert_eq!(
                mock.getattr("QPainterPath")?
                    .getattr("created")?
                    .extract::<usize>()?,
                5
            );
            assert_eq!(painter.getattr("drawn")?.len()?, 10);

            // Mutable list points nested inside tuples must fail with TypeError while immutable tuples cache.
            let list_pt = pyo3::types::PyList::new(py, [-97.0_f64, 35.0])?;
            let bad_poly = pyo3::types::PyTuple::new(py, [&list_pt])?;
            let bad_lines = pyo3::types::PyTuple::new(py, [&bad_poly])?;
            let list_err = ext
                .call_method1(
                    "draw_locator_lines",
                    (
                        &painter,
                        &bad_lines,
                        "#ffffff",
                        1.0_f64,
                        &rect,
                        [-100.0, 30.0, -90.0, 40.0],
                        &mock,
                        &mock,
                    ),
                )
                .unwrap_err();
            assert!(list_err.is_instance_of::<pyo3::exceptions::PyTypeError>(py));
            let good_lines = pyo3::types::PyTuple::new(py, [&poly1])?;
            for _ in 0..2 {
                ext.call_method1(
                    "draw_locator_lines",
                    (
                        &painter,
                        &good_lines,
                        "#ffffff",
                        1.0_f64,
                        &rect,
                        [-100.0, 30.0, -90.0, 40.0],
                        &mock,
                        &mock,
                    ),
                )?;
            }
            assert_eq!(
                mock.getattr("QPainterPath")?
                    .getattr("created")?
                    .extract::<usize>()?,
                7
            );
            assert_eq!(painter.getattr("drawn")?.len()?, 12);

            // Verify QPen is resolved before QColor
            let no_qpen = PyModule::new(py, "empty_qtgui")?;
            let err_qpen = ext
                .call_method1(
                    "draw_locator_lines",
                    (
                        &painter,
                        &lines,
                        "#ffffff",
                        1.0_f64,
                        &rect,
                        [-100.0, 30.0, -90.0, 40.0],
                        &mock,
                        &no_qpen,
                    ),
                )
                .unwrap_err();
            assert!(err_qpen.value(py).to_string().contains("QPen"));
            let err_qcolor = ext
                .call_method1(
                    "draw_locator_lines",
                    (
                        &painter,
                        &lines,
                        "#ffffff",
                        1.0_f64,
                        &rect,
                        [-100.0, 30.0, -90.0, 40.0],
                        &mock,
                        &mock.getattr("MissingColor")?,
                    ),
                )
                .unwrap_err();
            assert!(err_qcolor.value(py).to_string().contains("QColor"));
            Ok(())
        })
        .unwrap();
    }
}
