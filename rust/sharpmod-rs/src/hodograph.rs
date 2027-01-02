//! Hodograph framing and background styling, shared by both sounding views.
mod framing;
pub(crate) mod motion;
mod trace;

use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyCFunction, PyDict, PyList, PyModule, PySet, PyString, PyTuple},
};
use std::sync::Mutex;

pub(crate) const RING_LIMIT_KNOTS: u16 = 500;
const RING_LIMIT_METERS_PER_SECOND: u16 = 260;
pub(crate) const DEFAULT_TOP_PRESSURE: u16 = 150;
pub(crate) const TOP_PRESSURES: [u16; 3] = [100, DEFAULT_TOP_PRESSURE, 200];
pub(crate) const FRAMES: [&str; 5] = ["fit", "right", "left", "mean", "origin"];
pub(crate) const VECTOR_OPTIONS: [&str; 5] = ["all", "movers", "right", "left", "none"];

#[derive(Clone, Copy)]
pub(crate) struct HodographStyle {
    pub top_pressure: u16,
    pub right: bool,
    pub left: bool,
    extras: bool,
    critical_angle: bool,
}

impl HodographStyle {
    fn new(top_pressure: u16, vectors: &str, winter: bool) -> Self {
        Self {
            top_pressure,
            right: matches!(vectors, "all" | "movers" | "right"),
            left: matches!(vectors, "all" | "movers" | "left"),
            extras: vectors == "all",
            critical_angle: vectors == "all" && !winter,
        }
    }
}

pub(crate) fn style(widget: &Bound<'_, PyAny>) -> PyResult<HodographStyle> {
    match widget.getattr_opt("_sharpmod_hodo_style")? {
        Some(style) => {
            let (top_pressure, right, left, extras, critical_angle) = style.extract()?;
            Ok(HodographStyle {
                top_pressure,
                right,
                left,
                extras,
                critical_angle,
            })
        }
        None => Ok(HodographStyle::new(DEFAULT_TOP_PRESSURE, "all", false)),
    }
}

fn plotted_winds(hodo: &Bound<'_, PyAny>, settings: HodographStyle) -> PyResult<Vec<[f64; 2]>> {
    let prof = hodo.getattr("prof")?;
    let collection = hodo
        .getattr("prof_collections")?
        .get_item(hodo.getattr("pc_idx")?)?;
    let profiles = collection.call_method0("getCurrentProfs")?;
    let mut winds = Vec::new();
    for member in profiles.call_method0("values")?.try_iter()? {
        let member = member?;
        if member
            .getattr("wdir")?
            .call_method0("count")?
            .extract::<usize>()?
            > 1
        {
            winds.extend(
                trace::profile_trace(&member, settings.top_pressure)?
                    .into_iter()
                    .map(|level| level.wind),
            );
        }
    }
    let storm = hodo.getattr("srwind")?;
    let bunkers = prof.getattr("bunkers")?;
    for (show, offset) in [(settings.right, 0), (settings.left, 2)] {
        if show {
            winds.extend(motion::pair(&storm, offset)?);
            winds.extend(motion::pair(&bunkers, offset)?);
        }
    }
    if settings.extras {
        winds.extend(motion::pair(&hodo.getattr("mean_lcl_el")?, 0)?);
        for (u, v) in [
            ("corfidi_up_u", "corfidi_up_v"),
            ("corfidi_dn_u", "corfidi_dn_v"),
        ] {
            winds.extend(motion::components(&hodo.getattr(u)?, &hodo.getattr(v)?)?);
        }
    }
    Ok(winds)
}

#[pyfunction]
pub(crate) fn configure_hodograph_view(
    sw: &Bound<'_, PyAny>,
    view: &Bound<'_, PyDict>,
) -> PyResult<()> {
    let value = view.get_item("hodograph")?;
    let options = value
        .as_ref()
        .map(|value| value.cast::<PyDict>())
        .transpose()?;
    let option = |name| {
        options
            .map(|options| options.get_item(name))
            .transpose()
            .map(Option::flatten)
    };
    let top = option("topPressure")?
        .map(|value| value.extract())
        .transpose()?
        .unwrap_or(DEFAULT_TOP_PRESSURE);
    let winter = view
        .get_item("mode")?
        .map(|mode| mode.eq("winter"))
        .transpose()?
        .unwrap_or(false);
    let vectors = option("vectors")?
        .map(|value| value.extract::<String>())
        .transpose()?;
    let settings = HodographStyle::new(
        top,
        vectors
            .as_deref()
            .unwrap_or(if winter { "none" } else { "all" }),
        winter,
    );
    let frame = option("frame")?
        .map(|value| value.extract::<String>())
        .transpose()?;
    let hodo = sw.getattr("hodo")?;
    if settings.critical_angle != style(&hodo)?.critical_angle {
        if settings.critical_angle {
            hodo.delattr("drawCriticalAngle")?;
        } else {
            let no_angle = PyCFunction::new_closure(
                sw.py(),
                Some(c"omit_hodograph_critical_angle"),
                None,
                |args: &Bound<'_, PyTuple>, _: Option<&Bound<'_, PyDict>>| args.py().None(),
            )?;
            hodo.setattr("drawCriticalAngle", no_angle)?;
        }
    }
    let anchor = match frame.as_deref() {
        Some("right") => motion::pair(&hodo.getattr("srwind")?, 0)?,
        Some("left") => motion::pair(&hodo.getattr("srwind")?, 2)?,
        Some("mean") => motion::pair(&hodo.getattr("mean_lcl_el")?, 0)?,
        Some("origin") => Some([0., 0.]),
        _ => None,
    };
    let locator = native_locator_rect(&hodo)?;
    let reserve_captured = view
        .get_item("reserveLocator")?
        .map(|value| value.extract::<bool>())
        .transpose()?
        .unwrap_or(false);
    fit_and_redraw(&hodo, settings, anchor, locator, reserve_captured)
}

fn native_locator_rect(hodo: &Bound<'_, PyAny>) -> PyResult<Option<[f64; 4]>> {
    let py = hodo.py();
    let rect = PyModule::import(py, "sharpmod.viz.hodo_locator")?.call_method1(
        "locator_rect_for_widget",
        (hodo, PyModule::import(py, "qtpy.QtCore")?),
    )?;
    if rect.is_none() {
        return Ok(None);
    }
    let [left, top, right, bottom] =
        ["left", "top", "right", "bottom"].map(|edge| rect.call_method0(edge)?.extract());
    Ok(Some([left?, top?, right?, bottom?]))
}

#[pyfunction]
fn fit_hodograph_around_native_locator(sw: &Bound<'_, PyAny>) -> PyResult<()> {
    let hodo = sw.getattr("hodo")?;
    if let Some(locator) = native_locator_rect(&hodo)? {
        fit_and_redraw(&hodo, style(&hodo)?, None, Some(locator), false)?;
    }
    Ok(())
}

fn fit_and_redraw(
    hodo: &Bound<'_, PyAny>,
    settings: HodographStyle,
    anchor: Option<[f64; 2]>,
    native_locator: Option<[f64; 4]>,
    reserve_captured: bool,
) -> PyResult<()> {
    let width: f64 = hodo.call_method0("width")?.extract()?;
    let height: f64 = hodo.call_method0("height")?.extract()?;
    let size = [width, height];
    let locator = if reserve_captured {
        let frame = [
            hodo.getattr("tlx")?.extract()?,
            hodo.getattr("tly")?.extract()?,
        ];
        crate::locator_paths::captured_inset_rect(size, frame).or(native_locator)
    } else {
        native_locator
    };
    let framing::Viewport {
        origin: [x, y],
        scale,
    } = framing::fit_winds(&plotted_winds(hodo, settings)?, anchor, size, locator);
    let units = if hodo.getattr("wind_units")?.eq("m/s")? {
        PyModule::import(hodo.py(), "sharppy.sharptab.utils")?
            .call_method1("KTS2MS", (1.,))?
            .extract()?
    } else {
        1.
    };
    let display_scale = scale / units;
    hodo.setattr(
        "_sharpmod_hodo_style",
        (
            settings.top_pressure,
            settings.right,
            settings.left,
            settings.extras,
            settings.critical_angle,
        ),
    )?;
    hodo.setattr("center_loc", "centered")?;
    hodo.setattr(
        "centered",
        ((width * 0.5 - x) / scale, (y - height * 0.5) / scale),
    )?;
    hodo.setattr("centerx", x)?;
    hodo.setattr("centery", y)?;
    hodo.setattr("hodomag", width / display_scale)?;
    hodo.setattr("scale", display_scale)?;
    let bitmap = hodo.getattr("plotBitMap")?;
    bitmap.call_method1("fill", (hodo.getattr("bg_color")?,))?;
    hodo.call_method0("plotBackground")?;
    hodo.setattr("backgroundBitMap", bitmap.call_method0("copy")?)?;
    hodo.call_method0("clearData")?;
    hodo.call_method0("plotData")?;
    hodo.call_method0("update")?;
    Ok(())
}

#[pyfunction]
fn measure_hodograph_wind(sw: &Bound<'_, PyAny>) -> PyResult<f64> {
    let hodo = sw.getattr("hodo")?;
    Ok(plotted_winds(&hodo, style(&hodo)?)?
        .into_iter()
        .map(|[u, v]| u.hypot(v))
        .fold(0., f64::max))
}

#[pyfunction]
fn show_hodograph_extras(widget: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(style(widget)?.extras)
}

fn rings(increment: u16, metric: bool) -> Result<Vec<u16>, &'static str> {
    if increment == 0 {
        return Err("hodograph ring increment must be positive");
    }
    // 260 m/s includes the first 5 m/s mark past the 500-kt equivalent.
    let limit = if metric {
        RING_LIMIT_METERS_PER_SECOND
    } else {
        RING_LIMIT_KNOTS
    };
    let max_before = limit.saturating_sub(increment);
    let steps = usize::from(max_before / increment);
    let mut out = Vec::with_capacity(steps + 1);
    for step in 1..=steps {
        out.push(step as u16 * increment);
    }
    out.push(limit);
    Ok(out)
}

fn label_increment_for_scale(increment: u16, scale: f64) -> u16 {
    let step_pixels = f64::from(increment) * scale;
    // Leave room for a three-digit value and horizontal padding at logical density.
    let multiplier = [1, 2, 5, 10, 20]
        .into_iter()
        .find(|&factor| step_pixels * f64::from(factor) >= 30.)
        .unwrap_or(20);
    increment.saturating_mul(multiplier)
}

#[pyfunction]
fn configure_hodograph_rings(widget: &Bound<'_, PyAny>) -> PyResult<()> {
    let py = widget.py();
    let increment = widget
        .getattr(pyo3::intern!(py, "ring_increment"))?
        .extract()?;
    let wind_units = widget.getattr(pyo3::intern!(py, "wind_units"))?;
    let metric = if let Ok(s) = wind_units.cast::<PyString>() {
        s.to_str()? == "m/s"
    } else {
        wind_units.extract::<String>()? == "m/s"
    };
    let label_increment = if widget.hasattr(pyo3::intern!(py, "_sharpmod_hodo_style"))? {
        label_increment_for_scale(
            increment,
            widget.getattr(pyo3::intern!(py, "scale"))?.extract()?,
        )
    } else {
        increment
    };
    let values = rings(increment, metric).map_err(PyValueError::new_err)?;
    let labels = if label_increment == increment {
        PySet::new(py, &values)?
    } else {
        let label_values = rings(label_increment, metric).map_err(PyValueError::new_err)?;
        PySet::new(py, label_values)?
    };
    let rings_list = PyList::new(py, values)?;
    widget.setattr(pyo3::intern!(py, "rings"), rings_list)?;
    widget.setattr(pyo3::intern!(py, "_sharpmod_hodo_ring_labels"), labels)
}

enum ColorKey<'a> {
    Str(&'a str),
    RgbaF([u64; 4]),
}

impl ColorKey<'_> {
    fn into_owned(self) -> OwnedColorKey {
        match self {
            Self::Str(s) => OwnedColorKey::Str(s.to_owned()),
            Self::RgbaF(rgba) => OwnedColorKey::RgbaF(rgba),
        }
    }
}

enum OwnedColorKey {
    Str(String),
    RgbaF([u64; 4]),
}

impl OwnedColorKey {
    fn matches(&self, key: &ColorKey<'_>) -> bool {
        match (self, key) {
            (Self::Str(a), ColorKey::Str(b)) => a == b,
            (Self::RgbaF(a), ColorKey::RgbaF(b)) => a == b,
            _ => false,
        }
    }
}

struct CachedLabelPen {
    qpen_cls: Py<PyAny>,
    qcolor_cls: Py<PyAny>,
    color: OwnedColorKey,
    pen: Py<PyAny>,
}

// Cached 0.72-alpha speed-label pens; hodograph_speed_label_pen consumers
// pass them read-only to QPainter.setPen in sharpmod/render_patches/hodograph.py.
const SPEED_LABEL_PEN_CACHE_CAP: usize = 16;
static SPEED_LABEL_PEN_CACHE: Mutex<Vec<CachedLabelPen>> = Mutex::new(Vec::new());

fn extract_color_key<'a, 'py>(
    py: Python<'py>,
    fg_color: &'a Bound<'py, PyAny>,
    qcolor_cls: &Bound<'py, PyAny>,
) -> Option<ColorKey<'a>> {
    if let Ok(fg_py_str) = fg_color.cast_exact::<PyString>() {
        return fg_py_str.to_str().ok().map(ColorKey::Str);
    }
    if fg_color.get_type().is(qcolor_cls) {
        if fg_color
            .call_method0(pyo3::intern!(py, "isValid"))
            .and_then(|v| v.extract::<bool>())
            .ok()
            != Some(true)
        {
            return None;
        }
        let Ok((r, g, b, a)) = fg_color
            .call_method0(pyo3::intern!(py, "getRgbF"))
            .and_then(|v| v.extract::<(f64, f64, f64, f64)>())
        else {
            return None;
        };
        return Some(ColorKey::RgbaF([
            r.to_bits(),
            g.to_bits(),
            b.to_bits(),
            a.to_bits(),
        ]));
    }
    None
}

fn build_grid_pen<'py>(
    py: Python<'py>,
    qcolor_cls: &Bound<'py, PyAny>,
    qpen_cls: &Bound<'py, PyAny>,
    fg_color: &Bound<'py, PyAny>,
    opacity: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let color = qcolor_cls.call1((fg_color,))?;
    let alpha: f64 = color.call_method0(pyo3::intern!(py, "alphaF"))?.extract()?;
    color.call_method1(pyo3::intern!(py, "setAlphaF"), (alpha * opacity,))?;
    qpen_cls.call1((color,))
}

#[pyfunction]
fn hodograph_speed_label_pen<'py>(
    widget: &Bound<'py, PyAny>,
    speed: u16,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let py = widget.py();
    let labels = widget.getattr(pyo3::intern!(py, "_sharpmod_hodo_ring_labels"))?;
    let contains = if let Ok(set) = labels.cast_exact::<PySet>() {
        set.contains(speed)?
    } else {
        labels.contains(speed)?
    };
    if !contains {
        return Ok(None);
    }
    let fg_color = widget.getattr(pyo3::intern!(py, "fg_color"))?;
    let gui = PyModule::import(py, pyo3::intern!(py, "qtpy.QtGui"))?;
    let qpen_cls = gui.getattr(pyo3::intern!(py, "QPen"))?;
    let qcolor_cls = gui.getattr(pyo3::intern!(py, "QColor"))?;
    if let Some(color_key) = extract_color_key(py, &fg_color, &qcolor_cls) {
        let qpen_ptr = qpen_cls.as_ptr();
        let qcolor_ptr = qcolor_cls.as_ptr();
        {
            let cache = SPEED_LABEL_PEN_CACHE
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(entry) = cache.iter().find(|entry| {
                entry.qpen_cls.as_ptr() == qpen_ptr
                    && entry.qcolor_cls.as_ptr() == qcolor_ptr
                    && entry.color.matches(&color_key)
            }) {
                return Ok(Some(entry.pen.bind(py).clone()));
            }
        }
        let pen = build_grid_pen(py, &qcolor_cls, &qpen_cls, &fg_color, 0.72)?;
        let evicted = {
            let mut cache = SPEED_LABEL_PEN_CACHE
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if cache.iter().any(|entry| {
                entry.qpen_cls.as_ptr() == qpen_ptr
                    && entry.qcolor_cls.as_ptr() == qcolor_ptr
                    && entry.color.matches(&color_key)
            }) {
                None
            } else {
                let removed = if cache.len() >= SPEED_LABEL_PEN_CACHE_CAP {
                    Some(cache.remove(0))
                } else {
                    None
                };
                cache.push(CachedLabelPen {
                    qpen_cls: qpen_cls.unbind(),
                    qcolor_cls: qcolor_cls.unbind(),
                    color: color_key.into_owned(),
                    pen: pen.clone().unbind(),
                });
                removed
            }
        };
        drop(evicted);
        return Ok(Some(pen));
    }
    build_grid_pen(py, &qcolor_cls, &qpen_cls, &fg_color, 0.72).map(Some)
}

#[pyfunction]
fn draw_hodograph_axes(widget: &Bound<'_, PyAny>, painter: &Bound<'_, PyAny>) -> PyResult<()> {
    let py = widget.py();
    let x: f64 = widget.getattr(pyo3::intern!(py, "centerx"))?.extract()?;
    let y: f64 = widget.getattr(pyo3::intern!(py, "centery"))?.extract()?;
    let line = PyModule::import(py, pyo3::intern!(py, "qtpy.QtCore"))?
        .getattr(pyo3::intern!(py, "QLineF"))?;
    let gui = PyModule::import(py, pyo3::intern!(py, "qtpy.QtGui"))?;
    let qcolor_cls = gui.getattr(pyo3::intern!(py, "QColor"))?;
    let qpen_cls = gui.getattr(pyo3::intern!(py, "QPen"))?;
    let fg_color = widget.getattr(pyo3::intern!(py, "fg_color"))?;
    let pen = build_grid_pen(py, &qcolor_cls, &qpen_cls, &fg_color, 0.55)?;
    pen.call_method1(pyo3::intern!(py, "setWidthF"), (1.0,))?;
    painter.call_method1(pyo3::intern!(py, "setPen"), (pen,))?;
    let tly: f64 = widget.getattr(pyo3::intern!(py, "tly"))?.extract()?;
    let bry: f64 = widget.getattr(pyo3::intern!(py, "bry"))?.extract()?;
    let tlx: f64 = widget.getattr(pyo3::intern!(py, "tlx"))?.extract()?;
    let brx: f64 = widget.getattr(pyo3::intern!(py, "brx"))?.extract()?;
    let draw_line = pyo3::intern!(py, "drawLine");
    painter.call_method1(draw_line, (line.call1((x, tly, x, bry))?,))?;
    painter.call_method1(draw_line, (line.call1((tlx, y, brx, y))?,))?;
    Ok(())
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(configure_hodograph_rings, module)?)?;
    module.add_function(wrap_pyfunction!(hodograph_speed_label_pen, module)?)?;
    module.add_function(wrap_pyfunction!(draw_hodograph_axes, module)?)?;
    module.add_function(wrap_pyfunction!(trace::draw_hodograph_trace, module)?)?;
    module.add_function(wrap_pyfunction!(motion::draw_hodograph_movers, module)?)?;
    module.add_function(wrap_pyfunction!(configure_hodograph_view, module)?)?;
    module.add_function(wrap_pyfunction!(
        fit_hodograph_around_native_locator,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(measure_hodograph_wind, module)?)?;
    module.add_function(wrap_pyfunction!(show_hodograph_extras, module)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the pinned offscreen Qt rendering environment"]
    fn renders_pressure_choices_and_only_enabled_movers_in_severe_and_winter() {
        use pyo3::types::PyList;
        use std::path::Path;

        let _guard = crate::lock_python_backend_test();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/soundings/hrrr_point_36.68N_95.66W_f018.npz");
        let output =
            std::env::temp_dir().join(format!("sharpmod-hodograph-{}", std::process::id()));
        std::fs::create_dir_all(&output).unwrap();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let cli = PyModule::import(py, "sharpmod.rendering.cli")?;
            for (mode, top, frame, vectors, right, left, map) in [
                ("severe", 150, "fit", "all", true, true, false),
                ("severe", 100, "right", "right", true, false, false),
                ("severe", 200, "left", "left", false, true, false),
                ("winter", 100, "fit", "none", false, false, false),
                ("severe", 150, "fit", "all", true, true, true),
            ] {
                let view = PyDict::new(py);
                view.set_item("mode", mode)?;
                view.set_item("edits", PyList::empty(py))?;
                if map {
                    view.set_item("reserveLocator", true)?;
                }
                if top != 150 {
                    let settings = PyDict::new(py);
                    settings.set_item("topPressure", top)?;
                    settings.set_item("frame", frame)?;
                    settings.set_item("vectors", vectors)?;
                    view.set_item("hodograph", settings)?;
                }
                let view = crate::sounding_view::validate_sounding_view(py, view.as_any())?;
                let result = PyDict::new(py);
                let args = PyDict::new(py);
                args.set_item("view", view)?;
                args.set_item("view_result", &result)?;
                args.set_item("show_locator", map)?;
                args.set_item("image_mode", "hd")?;
                let suffix = if map { "-map" } else { "" };
                let png = output.join(format!("{mode}-{top}-{vectors}{suffix}.png"));
                cli.call_method("render", (&fixture, &png), Some(&args))?;
                assert!(std::fs::metadata(png)?.len() > 100_000);
                let points = result.get_item("points")?.unwrap();
                let ids: std::collections::HashSet<String> = points
                    .try_iter()?
                    .map(|point| point?.get_item("id")?.extract())
                    .collect::<PyResult<_>>()?;
                assert_eq!(ids.contains("storm:-1"), right);
                assert_eq!(ids.contains("storm:-2"), left);
                if map {
                    let bounds = result.get_item("locatorBounds")?.unwrap();
                    let right: f64 = bounds.get_item("right")?.extract()?;
                    let bottom: f64 = bounds.get_item("bottom")?.extract()?;
                    for point in points.try_iter()? {
                        let point = point?;
                        let id: String = point.get_item("id")?.extract()?;
                        if id.starts_with("wind:") || id.starts_with("storm:") {
                            let x: f64 = point.get_item("x")?.extract()?;
                            let y: f64 = point.get_item("y")?.extract()?;
                            assert!(x > right || y > bottom, "{id} overlaps the locator");
                        }
                    }
                }
                let levels = result.get_item("inspection")?.unwrap().get_item("levels")?;
                for level in levels.try_iter()? {
                    let level = level?;
                    let p: f64 = level.get_item("pressure")?.extract()?;
                    if [100., 125., 150., 175., 200.].contains(&p) {
                        let index: usize = level.get_item("index")?.extract()?;
                        assert_eq!(
                            ids.contains(&format!("wind:{index}")),
                            p >= f64::from(top),
                            "{mode} {top} mb view, {p} mb wind"
                        );
                    }
                }
            }
            Ok(())
        })
        .unwrap();
        println!("Hodograph PNGs: {}", output.display());
    }

    #[test]
    fn rings_reach_500_knots_and_its_metric_equivalent() {
        assert_eq!(
            rings(10, false).unwrap(),
            (1..=50).map(|step| step * 10).collect::<Vec<_>>()
        );
        let metric = rings(5, true).unwrap();
        assert_eq!(metric.len(), 52);
        assert_eq!(metric.first(), Some(&5));
        assert_eq!(metric.last(), Some(&260));
        assert!(metric.windows(2).all(|pair| pair[1] - pair[0] == 5));
        assert!(f64::from(*metric.last().unwrap()) >= 500. * 0.514444);
        assert!(rings(0, false).is_err());
    }

    #[test]
    fn wide_hodographs_space_out_labels_and_keep_the_outer_limit() {
        assert_eq!(label_increment_for_scale(10, 3.), 10);
        assert_eq!(
            rings(label_increment_for_scale(10, 1.7), false).unwrap(),
            (1..=25).map(|step| step * 20).collect::<Vec<_>>()
        );
        assert_eq!(
            rings(label_increment_for_scale(10, 0.75), false).unwrap(),
            (1..=10).map(|step| step * 50).collect::<Vec<_>>()
        );
        assert_eq!(
            rings(label_increment_for_scale(10, 0.25), false).unwrap(),
            vec![200, 500]
        );
        assert_eq!(rings(25, true).unwrap().last(), Some(&260));
    }

    #[test]
    fn a_fitted_hodograph_keeps_every_ten_knot_ring() {
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let widget = PyModule::import(py, "types")?
                .getattr("SimpleNamespace")?
                .call0()?;
            widget.setattr("ring_increment", 10)?;
            widget.setattr("wind_units", "knots")?;
            widget.setattr("_sharpmod_hodo_style", (150, true, true, true, true))?;
            widget.setattr("scale", 0.75)?;
            configure_hodograph_rings(&widget)?;
            let actual: Vec<u16> = widget.getattr("rings")?.extract()?;
            assert_eq!(actual, (1..=50).map(|i| i * 10).collect::<Vec<_>>());
            let labeled = widget.getattr("_sharpmod_hodo_ring_labels")?;
            assert!(!labeled.contains(10)?);
            assert!(labeled.contains(50)?);
            assert!(labeled.contains(500)?);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn configuring_rings_leaves_zoom_and_center_unchanged() {
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let widget = PyModule::import(py, "types")?
                .getattr("SimpleNamespace")?
                .call0()?;
            widget.setattr("ring_increment", 10)?;
            widget.setattr("wind_units", "knots")?;
            widget.setattr("rings", vec![10, 20])?;
            widget.setattr("hodomag", 160.0)?;
            widget.setattr("scale", 4.5)?;
            widget.setattr("centerx", 100.0)?;
            widget.setattr("centery", 200.0)?;
            configure_hodograph_rings(&widget)?;
            assert_eq!(
                widget.getattr("rings")?.extract::<Vec<u16>>()?,
                rings(10, false).unwrap()
            );
            for (name, expected) in [
                ("hodomag", 160.0),
                ("scale", 4.5),
                ("centerx", 100.0),
                ("centery", 200.0),
            ] {
                assert_eq!(widget.getattr(name)?.extract::<f64>()?, expected);
            }
            widget.setattr("wind_units", "m/s")?;
            widget.setattr("ring_increment", 5)?;
            configure_hodograph_rings(&widget)?;
            assert_eq!(
                widget.getattr("rings")?.extract::<Vec<u16>>()?,
                rings(5, true).unwrap()
            );
            Ok(())
        })
        .unwrap();
    }

    #[test]
    #[ignore = "requires the pinned SHARPpy/Qt environment and an offscreen platform"]
    fn qt_background_reapplies_rings_after_initialization_and_centering() {
        std::env::set_var("QT_QPA_PLATFORM", "offscreen");
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let extension = PyModule::import(py, "sharpmod_rs")?;
            register(&extension)?;
            PyModule::import(py, "sharpmod.rendering.cli")?;
            PyModule::import(py, "sharpmod.render_patches.later_skewt")?
                .call_method0("_install_hodo_label_fit")?;

            let application = PyModule::import(py, "qtpy.QtWidgets")?.getattr("QApplication")?;
            let current = application.call_method0("instance")?;
            let _app = if current.is_none() {
                application.call1((vec!["hodograph-test"],))?
            } else {
                current
            };
            let widget = PyModule::import(py, "sharppy.viz.hodo")?
                .getattr("plotHodo")?
                .call0()?;
            assert_eq!(
                widget.getattr("rings")?.extract::<Vec<u16>>()?,
                rings(10, false).unwrap()
            );
            widget.call_method1("center_hodo", ((35.0, -25.0),))?;
            let before = ["hodomag", "scale", "centerx", "centery"]
                .map(|name| widget.getattr(name)?.extract::<f64>())
                .into_iter()
                .collect::<PyResult<Vec<_>>>()?;
            widget.setattr("rings", vec![10, 20])?;
            widget.call_method0("plotBackground")?;
            assert_eq!(
                widget.getattr("rings")?.extract::<Vec<u16>>()?,
                rings(10, false).unwrap()
            );
            for (index, name) in ["hodomag", "scale", "centerx", "centery"]
                .iter()
                .enumerate()
            {
                assert_eq!(widget.getattr(*name)?.extract::<f64>()?, before[index]);
            }
            widget.call_method0("initUI")?;
            assert_eq!(
                widget.getattr("rings")?.extract::<Vec<u16>>()?,
                rings(10, false).unwrap()
            );
            widget.setattr("wind_units", "m/s")?;
            widget.setattr("ring_increment", 5)?;
            widget.call_method0("plotBackground")?;
            assert_eq!(
                widget.getattr("rings")?.extract::<Vec<u16>>()?,
                rings(5, true).unwrap()
            );

            let gui = PyModule::import(py, "qtpy.QtGui")?;
            let picture = gui.getattr("QPicture")?.call0()?;
            let painter = gui.getattr("QPainter")?.call1((&picture,))?;
            for foreground in ["#ffffff", "#151922"] {
                let color = gui.getattr("QColor")?.call1((foreground,))?;
                widget.setattr("fg_color", &color)?;
                widget.call_method1("draw_axes", (&painter,))?;
                let pen = painter.call_method0("pen")?;
                assert_eq!(pen.call_method0("widthF")?.extract::<f64>()?, 1.0);
                let tint = pen.call_method0("color")?;
                assert!((tint.call_method0("alphaF")?.extract::<f64>()? - 0.55).abs() < 1e-3);
                assert_eq!(tint.call_method0("name")?.extract::<String>()?, foreground);
                widget.call_method1("draw_ring", (10, &painter))?;
                let tint = painter.call_method0("pen")?.call_method0("color")?;
                assert!((tint.call_method0("alphaF")?.extract::<f64>()? - 0.72).abs() < 1e-3);
                assert_eq!(tint.call_method0("name")?.extract::<String>()?, foreground);
                assert_eq!(color.call_method0("alpha")?.extract::<u8>()?, 255);
            }
            painter.call_method0("end")?;
            widget.call_method0("close")?;
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn rings_match_reference_across_increments_and_units() {
        let ref_rings = |increment: u16, metric: bool| -> Result<Vec<u16>, &'static str> {
            if increment == 0 {
                return Err("hodograph ring increment must be positive");
            }
            let limit = if metric {
                RING_LIMIT_METERS_PER_SECOND
            } else {
                RING_LIMIT_KNOTS
            };
            Ok((1..=limit / increment)
                .map(|i| i * increment)
                .take_while(|&speed| speed <= limit.saturating_sub(increment))
                .chain(std::iter::once(limit))
                .collect())
        };
        assert_eq!(rings(0, false), ref_rings(0, false));
        assert_eq!(rings(0, true), ref_rings(0, true));
        for metric in [false, true] {
            for inc in 1..=600 {
                assert_eq!(
                    rings(inc, metric),
                    ref_rings(inc, metric),
                    "metric={metric} inc={inc}"
                );
            }
        }
    }

    #[test]
    fn speed_label_pen_cache_and_axes_preserve_qt_semantics() {
        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let runner = PyModule::from_code(
                py,
                pyo3::ffi::c_str!(
                    r##"
import sys
import types

def with_mock_qt(fn):
    saved = {k: sys.modules.get(k) for k in ("qtpy", "qtpy.QtGui", "qtpy.QtCore")}
    try:
        def make_qt(pen_tag="A"):
            calls = []
            class MockColor:
                def __init__(self, spec):
                    if isinstance(spec, MockColor):
                        self.spec = spec.spec
                        self._valid = spec._valid
                        self._rgba = spec._rgba
                    elif isinstance(spec, str) and len(spec) == 7 and spec.startswith("#"):
                        self.spec = spec
                        self._valid = True
                        r = int(spec[1:3], 16) / 255.0
                        g = int(spec[3:5], 16) / 255.0
                        b = int(spec[5:7], 16) / 255.0
                        self._rgba = (r, g, b, 1.0)
                    elif isinstance(spec, str):
                        self.spec = spec
                        self._valid = True
                        self._rgba = (0.5, 0.5, 0.5, 1.0)
                    else:
                        self.spec = spec
                        self._valid = False
                        self._rgba = (0.0, 0.0, 0.0, 1.0)
                def isValid(self):
                    return self._valid
                def getRgbF(self):
                    return self._rgba
                def setRgbF(self, r, g, b, a=1.0):
                    self._rgba = (float(r), float(g), float(b), float(a))
                def alphaF(self):
                    return self._rgba[3]
                def setAlphaF(self, a):
                    r, g, b, _ = self._rgba
                    self._rgba = (r, g, b, float(a))
            class MockPen:
                def __init__(self, color):
                    self.color = color
                    self.width = None
                    self.tag = pen_tag
                    calls.append((color.spec, color.alphaF()))
                def setWidthF(self, w):
                    self.width = w
            class MockLineF:
                def __init__(self, x1, y1, x2, y2):
                    self.coords = (x1, y1, x2, y2)
            qtpy = types.ModuleType("qtpy")
            gui = types.ModuleType("qtpy.QtGui")
            core = types.ModuleType("qtpy.QtCore")
            gui.QColor = MockColor
            gui.QPen = MockPen
            core.QLineF = MockLineF
            qtpy.QtGui = gui
            qtpy.QtCore = core
            sys.modules["qtpy"] = qtpy
            sys.modules["qtpy.QtGui"] = gui
            sys.modules["qtpy.QtCore"] = core
            return calls, MockColor
        return fn(make_qt)
    finally:
        for k, v in saved.items():
            if v is None:
                sys.modules.pop(k, None)
            else:
                sys.modules[k] = v
"##
                ),
                pyo3::ffi::c_str!("hodo_qt_mock.py"),
                pyo3::ffi::c_str!("hodo_qt_mock"),
            )?;

            let test_fn = PyCFunction::new_closure(
                py,
                Some(c"run_test"),
                None,
                |args: &Bound<'_, PyTuple>, _| -> PyResult<Py<PyAny>> {
                    let py = args.py();
                    let make_qt = args.get_item(0)?;
                    let pair1 = make_qt.call1(("A",))?;
                    let calls1 = pair1.get_item(0)?;
                    let color_cls1 = pair1.get_item(1)?;

                    let ns = PyModule::import(py, "types")?.getattr("SimpleNamespace")?;
                    let widget = ns.call0()?;
                    widget.setattr("ring_increment", 10)?;
                    widget.setattr("wind_units", "knots")?;
                    widget.setattr("fg_color", "#ffffff")?;
                    configure_hodograph_rings(&widget)?;

                    // Non-member speed returns None without touching QPen/QColor.
                    assert!(hodograph_speed_label_pen(&widget, 15)?.is_none());
                    assert_eq!(calls1.len()?, 0);

                    // Member speed with str populates cache on first call, hits on second.
                    let p1 = hodograph_speed_label_pen(&widget, 10)?.unwrap();
                    let p2 = hodograph_speed_label_pen(&widget, 20)?.unwrap();
                    assert_eq!(calls1.len()?, 1);
                    assert!(p1.is(&p2));
                    assert_eq!(p1.getattr("tag")?.extract::<String>()?, "A");

                    // QColor fg_color populates cache and hits on subsequent rings.
                    let obj_color = color_cls1.call1(("#abcdef",))?;
                    widget.setattr("fg_color", &obj_color)?;
                    let p3 = hodograph_speed_label_pen(&widget, 10)?.unwrap();
                    let p3_hit = hodograph_speed_label_pen(&widget, 20)?.unwrap();
                    assert_eq!(calls1.len()?, 2);
                    assert!(!p3.is(&p1));
                    assert!(p3_hit.is(&p3));

                    // In-place alpha or RGB mutation on the same QColor instance must miss cache.
                    obj_color.call_method1("setAlphaF", (0.5_f64,))?;
                    let p_alpha = hodograph_speed_label_pen(&widget, 10)?.unwrap();
                    assert_eq!(calls1.len()?, 3);
                    assert!(!p_alpha.is(&p3));

                    obj_color.call_method1("setRgbF", (0.1_f64, 0.2_f64, 0.3_f64, 0.5_f64))?;
                    let p_rgb = hodograph_speed_label_pen(&widget, 10)?.unwrap();
                    assert_eq!(calls1.len()?, 4);
                    assert!(!p_rgb.is(&p3));
                    assert!(!p_rgb.is(&p_alpha));

                    // Invalid QColor and non-str/non-QColor objects bypass cache cleanly.
                    let invalid_color = color_cls1.call1((py.None(),))?;
                    widget.setattr("fg_color", &invalid_color)?;
                    let p_inv1 = hodograph_speed_label_pen(&widget, 10)?.unwrap();
                    let p_inv2 = hodograph_speed_label_pen(&widget, 20)?.unwrap();
                    assert_eq!(calls1.len()?, 6);
                    assert!(!p_inv2.is(&p_inv1));

                    widget.setattr("fg_color", ns.call0()?)?;
                    let p_other1 = hodograph_speed_label_pen(&widget, 10)?.unwrap();
                    let p_other2 = hodograph_speed_label_pen(&widget, 20)?.unwrap();
                    assert_eq!(calls1.len()?, 8);
                    assert!(!p_other2.is(&p_other1));

                    // Swapping QtGui to a new MockPen class B must not collide in cache.
                    let pair2 = make_qt.call1(("B",))?;
                    let calls2 = pair2.get_item(0)?;
                    widget.setattr("fg_color", "#ffffff")?;
                    let p4 = hodograph_speed_label_pen(&widget, 10)?.unwrap();
                    assert_eq!(calls2.len()?, 1);
                    assert_eq!(p4.getattr("tag")?.extract::<String>()?, "B");

                    // draw_hodograph_axes draws two lines with width 1.0 and 0.55 alpha.
                    let painter_mod = PyModule::from_code(
                        py,
                        pyo3::ffi::c_str!(
                            r#"
class Painter:
    def __init__(self):
        self.pen = None
        self.lines = []
    def setPen(self, p): self.pen = p
    def drawLine(self, line): self.lines.append(line.coords)
"#
                        ),
                        pyo3::ffi::c_str!("painter_mock.py"),
                        pyo3::ffi::c_str!("painter_mock"),
                    )?;
                    let painter = painter_mod.getattr("Painter")?.call0()?;
                    widget.setattr("centerx", 100.0)?;
                    widget.setattr("centery", 200.0)?;
                    widget.setattr("tlx", 10.0)?;
                    widget.setattr("tly", 20.0)?;
                    widget.setattr("brx", 310.0)?;
                    widget.setattr("bry", 420.0)?;
                    draw_hodograph_axes(&widget, &painter)?;
                    assert_eq!(
                        painter.getattr("pen")?.getattr("width")?.extract::<f64>()?,
                        1.0
                    );
                    assert_eq!(calls2.len()?, 2);
                    assert_eq!(
                        painter
                            .getattr("lines")?
                            .extract::<Vec<(f64, f64, f64, f64)>>()?,
                        vec![(100.0, 20.0, 100.0, 420.0), (10.0, 200.0, 310.0, 200.0)]
                    );
                    Ok(py.None())
                },
            )?;
            runner.getattr("with_mock_qt")?.call1((test_fn,))?;
            Ok(())
        })
        .unwrap();
    }
}
