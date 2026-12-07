use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};

pub(super) fn components(u: &Bound<'_, PyAny>, v: &Bound<'_, PyAny>) -> PyResult<Option<[f64; 2]>> {
    let number = PyModule::import(u.py(), "sharpmod.bridge.params")?.getattr("num")?;
    let u: Option<f64> = number.call1((u,))?.extract()?;
    let v: Option<f64> = number.call1((v,))?.extract()?;
    Ok(u.zip(v).map(|(u, v)| [u, v]))
}

pub(crate) fn pair(values: &Bound<'_, PyAny>, offset: usize) -> PyResult<Option<[f64; 2]>> {
    components(&values.get_item(offset)?, &values.get_item(offset + 1)?)
}

#[pyfunction]
pub(super) fn draw_hodograph_movers(
    hodo: &Bound<'_, PyAny>,
    painter: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let settings = super::style(hodo)?;
    if !settings.right && !settings.left {
        return Ok(());
    }
    let py = hodo.py();
    let prof = hodo.getattr("prof")?;
    let storm = hodo.getattr("srwind")?;
    let bunkers = prof.getattr("bunkers")?;
    let core = PyModule::import(py, "qtpy.QtCore")?;
    let gui = PyModule::import(py, "qtpy.QtGui")?;
    let interp = PyModule::import(py, "sharppy.sharptab.interp")?;
    let pen = gui.getattr("QPen")?;
    let normal = pen.call1((hodo.getattr("fg_color")?, 1))?;
    let position = |[u, v]: [f64; 2]| -> PyResult<(f64, f64)> {
        hodo.call_method1("uv_to_pix", (u, v))?.extract()
    };
    let line = core.getattr("QLineF")?;
    let point = core.getattr("QPointF")?;
    let rect = core.getattr("QRectF")?;
    let align = core.getattr("Qt")?.getattr("AlignCenter")?;
    let occupied = hodo
        .getattr("_sharpmod_hodo_annotation_rects")?
        .cast_into::<PyList>()?;
    let mut labels = Vec::new();
    let use_left: bool = hodo.getattr("use_left")?.extract()?;
    for (show, left, offset, label, vector_name) in [
        (settings.right, false, 0, "RM", "bunkers_right_vec"),
        (settings.left, true, 2, "LM", "bunkers_left_vec"),
    ] {
        if !show {
            continue;
        }
        let Some(storm_wind) = pair(&storm, offset)? else {
            continue;
        };
        painter.call_method1("setPen", (&normal,))?;
        if let Some(bunkers_wind) = pair(&bunkers, offset)? {
            let (x, y) = position(bunkers_wind)?;
            painter.call_method1("drawLine", (line.call1((x - 2., y, x + 2., y))?,))?;
            painter.call_method1("drawLine", (line.call1((x, y - 2., x, y + 2.))?,))?;
        }
        let (x, y) = position(storm_wind)?;
        painter.call_method1("drawEllipse", (point.call1((x, y))?, 5., 5.))?;
        let marker = rect.call1((x - 5., y - 5., 10., 10.))?;
        occupied.append(&marker)?;
        labels.push((label, vector_name, marker));

        if left == use_left {
            let number = PyModule::import(py, "sharpmod.bridge.params")?.getattr("num")?;
            let top: Option<f64> = number.call1((hodo.getattr("ptop")?,))?.extract()?;
            let bottom: Option<f64> = number.call1((hodo.getattr("pbottom")?,))?.extract()?;
            if let Some((top, bottom)) = top.zip(bottom) {
                painter.call_method1(
                    "setPen",
                    (pen.call1((hodo.getattr("eff_inflow_color")?, 1))?,),
                )?;
                for p in [bottom, top] {
                    let wind = interp.call_method1("components", (&prof, p))?;
                    if let Some(wind) = pair(&wind, 0)? {
                        let (u, v) = position(wind)?;
                        painter.call_method1("drawLine", (line.call1((x, y, u, v))?,))?;
                    }
                }
            }
        }
    }

    let font = hodo.getattr("label_font")?;
    let metrics = gui.getattr("QFontMetrics")?.call1((&font,))?;
    let height: i32 = metrics.call_method0("height")?.extract()?;
    let metric = hodo.getattr("wind_units")?.eq("m/s")?;
    let utils = PyModule::import(py, "sharppy.sharptab.utils")?;
    let placement = PyModule::import(py, "sharpmod.render_patches.hodo_legacy")?
        .getattr("_place_hodo_annotation_rect")?;
    let kwargs = PyDict::new(py);
    kwargs.set_item("occupied", &occupied)?;
    painter.call_method1("setFont", (font,))?;
    painter.call_method1("setPen", (normal,))?;
    for (label, name, marker) in labels {
        let (direction, speed): (f64, f64) = hodo.getattr(name)?.extract()?;
        let speed: f64 = if metric {
            utils.call_method1("KTS2MS", (speed,))?.extract()?
        } else {
            speed
        };
        let text = format!("{direction:.0}/{speed:.0} {label}");
        let width: i32 = metrics
            .call_method1("horizontalAdvance", (&text,))?
            .extract()?;
        let label_rect =
            placement.call((hodo, &core, marker, width + 4, height + 2), Some(&kwargs))?;
        painter.call_method1("drawText", (&label_rect, &align, text))?;
        occupied.append(label_rect)?;
    }
    Ok(())
}
