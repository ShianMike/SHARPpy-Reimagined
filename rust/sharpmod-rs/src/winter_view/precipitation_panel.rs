//! Precipitation estimates, a double-width source and native possible hazard.
use super::{panels::*, *};
use crate::winter::diagnostics::WinterDiagnostics;
use std::fmt::Write;

fn centered(svg: &mut String, x: f64, y: f64, size: i32, label: &str, color: &str) {
    let _ = write!(svg, "<text x=\"{x:.1}\" y=\"{y:.1}\" font-size=\"{size}\" text-anchor=\"middle\" fill=\"{color}\">{}</text>", escape(label));
}

pub(super) fn render(
    d: &WinterDiagnostics,
    prof: &Bound<'_, PyAny>,
    p: &Palette,
    [width, height]: [i32; 2],
    (hazard, hazard_color): (&str, &str),
) -> PyResult<String> {
    let w = f64::from(width);
    let h = f64::from(height);
    let slot = w / 4.;
    let header_height = 34.;
    let hazard_top = h - 54.;
    let phase_center = (63. + h - 26.) / 2.;
    let source_center = (header_height + hazard_top) / 2.;
    let mut svg = canvas(width, height, p);
    heading_band(&mut svg, 0., 0., w, header_height, p);
    let _ = write!(
        svg,
        "<rect x=\"0.5\" y=\"0.5\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{}\"/>",
        width - 1,
        height - 1,
        p.fg
    );
    line(&mut svg, slot, header_height, slot, h, &p.fg, 0.4);
    line(&mut svg, slot * 2., 0., slot * 2., h, &p.fg, 0.6);
    svg.push_str("<g font-weight=\"bold\">");
    centered(
        &mut svg,
        slot,
        23.,
        16,
        "Estimated Surface Precipitation",
        &p.fg,
    );
    centered(&mut svg, slot * 3., 23., 16, "Precipitation Source", &p.fg);
    svg.push_str("</g>");
    let py = prof.py();
    let renderer = PyModule::import(py, "qtpy.QtSvg")?
        .getattr("QSvgRenderer")?
        .call0()?;
    let resolve = PyModule::import(py, "sharpmod.viz.colors")?.getattr("resolve_theme_color")?;
    let spc: String = prof.getattr("precip_type")?.extract()?;
    for (i, (method, value)) in [
        ("Bourgouin/Birk", d.ptype),
        ("SPC / SHARPpy", spc.trim_end_matches('.')),
    ]
    .into_iter()
    .enumerate()
    {
        let x = slot * (i as f64 + 0.5);
        centered(&mut svg, x, 55., 14, method, &p.fg);
        let lower = value.to_lowercase();
        let color = if lower.contains("freezing") {
            "#e274c5"
        } else if lower.contains("snow") {
            p.wet.as_str()
        } else if lower.contains("ice") {
            "#c58ce7"
        } else {
            p.fg.as_str()
        };
        let color: String = resolve.call1((color, &p.bg, &p.fg))?.extract()?;
        let label = value.to_uppercase().replace('/', " / ");
        let size = 22;
        let lines = wrap_svg_text(&renderer, &label, slot - 24., size, true)?;
        svg.push_str("<g font-weight=\"bold\">");
        for (j, label) in lines.iter().enumerate() {
            let y = phase_center + 8. + (j as f64 - (lines.len() - 1) as f64 / 2.) * 25.;
            centered(&mut svg, x, y, size, label, &color);
        }
        svg.push_str("</g>");
        if i == 0 {
            svg.push_str("<g fill-opacity=\"0.78\">");
            centered(&mut svg, x, h - 12., 11, "Experimental layer method", &p.fg);
            svg.push_str("</g>");
        }
    }
    let x = slot * 3.;
    if let Some(source) = d.source {
        let color: String = resolve.call1(("#c58ce7", &p.bg, &p.fg))?.extract()?;
        svg.push_str("<g font-weight=\"bold\">");
        centered(
            &mut svg,
            x,
            source_center - 2.,
            22,
            &format!("{:.2} km AGL", source.z / 1000.),
            &color,
        );
        svg.push_str("</g>");
        centered(
            &mut svg,
            x,
            source_center + 21.,
            15,
            &format!("{:.0} hPa · {:.1} °C", source.p, source.t),
            &p.fg,
        );
    } else {
        centered(&mut svg, x, source_center + 6., 17, "Not identified", &p.fg);
    }
    line(&mut svg, slot * 2., hazard_top, w, hazard_top, &p.fg, 0.4);
    centered(
        &mut svg,
        x,
        hazard_top + 19.,
        13,
        "Severe Weather Possible Hazard Type",
        &p.fg,
    );
    svg.push_str("<g font-weight=\"bold\">");
    centered(&mut svg, x, h - 11., 19, hazard, hazard_color);
    svg.push_str("</g>");
    svg.push_str("</g></svg>");
    Ok(svg)
}
