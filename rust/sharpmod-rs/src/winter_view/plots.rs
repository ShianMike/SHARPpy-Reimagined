use super::*;
use crate::skewt_annotations::{draw_layer_bracket, growth_zone_color, temperature_column};
use crate::winter::diagnostics::WinterDiagnostics;

// Keep winter markers clear of the existing omega meter, including bars whose
// values extend beyond its +/-10 scale. Use the same geometry as severe mode.
fn annotation_left(sound: &Bound<'_, PyAny>) -> PyResult<f64> {
    let py = sound.py();
    let left: f64 = sound.getattr("lpad")?.extract()?;
    let band = PyModule::import(py, "sharpmod.render_patches.skewt_labels")?.call_method1(
        "_skewt_omega_band",
        (sound, PyModule::import(py, "qtpy.QtGui")?),
    )?;
    if band.is_none() {
        return Ok(left + 8.);
    }
    let (_, right): (f64, f64) = band.extract()?;
    Ok((left + 8.).max(right + 12.))
}

pub(super) fn winter_markers(
    sound: &Bound<'_, PyAny>,
    hodo: &Bound<'_, PyAny>,
    data: &WinterProfile,
    d: &WinterDiagnostics,
    hodo_only: bool,
) -> PyResult<()> {
    let py = sound.py();
    let gui = PyModule::import(py, "qtpy.QtGui")?;
    let core = PyModule::import(py, "qtpy.QtCore")?;
    for (widget, is_hodo) in [(sound, false), (hodo, true)] {
        if hodo_only && !is_hodo {
            continue;
        }
        let qp = gui
            .getattr("QPainter")?
            .call1((widget.getattr("plotBitMap")?,))?;
        let result = (|| -> PyResult<()> {
            let font = gui.getattr("QFont")?.call0()?;
            font.call_method1("setPixelSize", (12,))?;
            qp.call_method1("setFont", (&font,))?;
            if is_hodo {
                for (label, uv, color, offset) in [
                    ("PBL", d.pbl_wind, "#eab566", -10.),
                    ("DGZ", d.dgz_wind, "#70b9ec", 20.),
                ] {
                    if !uv.iter().all(|v| v.is_finite()) {
                        continue;
                    }
                    let (x, y): (f64, f64) =
                        hodo.call_method1("uv_to_pix", (uv[0], uv[1]))?.extract()?;
                    let pen = gui
                        .getattr("QPen")?
                        .call1((gui.getattr("QColor")?.call1((color,))?,))?;
                    pen.call_method1("setWidthF", (2.,))?;
                    qp.call_method1("setPen", (pen,))?;
                    qp.call_method1(
                        "drawEllipse",
                        (core.getattr("QPointF")?.call1((x, y))?, 5., 5.),
                    )?;
                    qp.call_method1(
                        "drawText",
                        (core.getattr("QPointF")?.call1((x + 9., y + offset))?, label),
                    )?;
                }
            } else {
                let left = annotation_left(sound)?;
                let scale: f64 = sound.getattr("scale")?.extract()?;
                let origin: f64 = sound.getattr("originy")?.extract()?;
                let top: f64 = sound.getattr("tpad")?.extract()?;
                let bottom: f64 = sound.getattr("bry")?.extract()?;
                let y = |p: f64| -> PyResult<f64> {
                    Ok((origin
                        + sound.call_method1("pres_to_pix", (p,))?.extract::<f64>()? / scale)
                        .clamp(top, bottom))
                };
                for (label, level, color) in [
                    ("PBL", d.pbl, "#eab566"),
                    ("FRZ", data.freezing.first().copied(), "#70b9ec"),
                    ("WB0", data.wet_zero.first().copied(), "#b591e8"),
                ] {
                    if let Some(l) = level {
                        qp.call_method1("setPen", (gui.getattr("QColor")?.call1((color,))?,))?;
                        let x = left
                            + match label {
                                "PBL" => 190.,
                                "FRZ" => 260.,
                                _ => 330.,
                            };
                        qp.call_method1(
                            "drawText",
                            (core.getattr("QPointF")?.call1((x, y(l.p)? - 3.))?, label),
                        )?;
                    }
                }
            }
            Ok(())
        })();
        qp.call_method0("end")?;
        result?;
    }
    Ok(())
}

pub(super) fn skew_layers(
    sound: &Bound<'_, PyAny>,
    data: &WinterProfile,
    diagnostics: &WinterDiagnostics,
) -> PyResult<()> {
    let painter = PyModule::import(sound.py(), "qtpy.QtGui")?
        .getattr("QPainter")?
        .call1((sound.getattr("plotBitMap")?,))?;
    let result = paint_skew_layers(sound, &painter, data, diagnostics);
    painter.call_method0("end")?;
    result
}

pub(super) fn paint_skew_layers(
    sound: &Bound<'_, PyAny>,
    painter: &Bound<'_, PyAny>,
    data: &WinterProfile,
    diagnostics: &WinterDiagnostics,
) -> PyResult<()> {
    let py = sound.py();
    let qcolor = PyModule::import(py, "qtpy.QtGui")?.getattr("QColor")?;
    let rect = PyModule::import(py, "qtpy.QtCore")?.getattr("QRectF")?;
    let left: f64 = sound.getattr("lpad")?.extract()?;
    let right: f64 = sound.getattr("brx")?.extract()?;
    let scale: f64 = sound.getattr("scale")?.extract()?;
    let origin: f64 = sound.getattr("originy")?.extract()?;
    let marker_x = temperature_column(sound, -35.0, scale)?;
    let top: f64 = sound.getattr("tpad")?.extract()?;
    let bottom: f64 = sound.getattr("bry")?.extract()?;
    let y = |p: f64| -> PyResult<f64> {
        Ok(
            (origin + sound.call_method1("pres_to_pix", (p,))?.extract::<f64>()? / scale)
                .clamp(top, bottom),
        )
    };
    painter.call_method1(
        "setClipRect",
        (rect.call1((left, top, right - left, bottom - top))?,),
    )?;
    let fill = qcolor.call1(("#70b9ec",))?;
    fill.call_method1("setAlpha", (26,))?;
    let mut bands = Vec::with_capacity(data.dgz.len());
    for layer in &data.dgz {
        let a = y(layer.top.p)?;
        let b = y(layer.bottom.p)?;
        if b <= a {
            continue;
        }
        bands.push((a, b));
        painter.call_method1(
            "fillRect",
            (rect.call1((left, a, right - left, b - a))?, &fill),
        )?;
    }
    if !bands.is_empty() && (left..=right).contains(&marker_x) {
        let color = growth_zone_color(sound)?;
        for (a, b) in bands {
            draw_layer_bracket(
                sound,
                painter,
                (marker_x, a, b),
                Some(("DGZ", f64::NEG_INFINITY)),
                &color,
                false,
            )?;
        }
    }
    let resolve = PyModule::import(py, "sharpmod.viz.colors")?.getattr("resolve_theme_color")?;
    let bg = sound.getattr("bg_color")?.call_method0("name")?;
    let fg = sound.getattr("fg_color")?.call_method0("name")?;
    // Cloud and icing keep their temperature columns. Warm layers sit
    // beside the wind barbs, with room for the end caps and horizontal title.
    for (label, layers, x, color, max_base) in [
        (
            "CLOUD",
            &diagnostics.clouds,
            temperature_column(sound, 20., scale)?,
            "#aaaaaa",
            f64::INFINITY,
        ),
        (
            "ICING",
            &data.icing,
            temperature_column(sound, 30., scale)?,
            "#d994c5",
            f64::INFINITY,
        ),
        (
            "WARM",
            &data.warm,
            right - 34.,
            "#f2a45e",
            crate::winter::WARM_BASE_LIMIT_M,
        ),
    ] {
        if layers.is_empty() || !(left + 10. ..=right - 10.).contains(&x) {
            continue;
        }
        let color = qcolor.call1((resolve.call1((color, &bg, &fg))?,))?;
        let mut title = Some((label, top + 2.));
        // Layers are resolved from the ground up. Label the uppermost
        // visible segment once, leaving all gaps between segments visible.
        for layer in layers.iter().rev().filter(|l| l.bottom.z < max_base) {
            let (a, b) = (y(layer.top.p)?, y(layer.bottom.p)?);
            if a < b {
                draw_layer_bracket(sound, painter, (x, a, b), title.take(), &color, false)?;
            }
        }
    }
    Ok(())
}
