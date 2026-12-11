//! Shared vector typography and the sounding palette.
use super::*;

use std::fmt::Write;

const FONT_FAMILY: &str = "Space Grotesk";

pub(super) struct Palette {
    pub bg: String,
    pub fg: String,
    pub temp: String,
    pub dew: String,
    pub wet: String,
}
impl Palette {
    pub fn from_widget(widget: &Bound<'_, PyAny>) -> PyResult<Self> {
        let color = |key: &str| -> PyResult<String> {
            PyModule::import(widget.py(), "qtpy.QtGui")?
                .getattr("QColor")?
                .call1((widget.getattr(key)?,))?
                .call_method0("name")?
                .extract()
        };
        Ok(Self {
            bg: color("bg_color")?,
            fg: color("fg_color")?,
            temp: color("temp_color")?,
            dew: color("dewp_color")?,
            wet: color("wetbulb_color")?,
        })
    }
}
pub(super) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub(super) fn canvas(w: i32, h: i32, p: &Palette) -> String {
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\" fill=\"{}\"/><g font-family=\"{FONT_FAMILY}\" fill=\"{}\">", p.bg, p.fg)
}
pub(super) fn text(svg: &mut String, x: f64, y: f64, size: i32, value: &str, color: &str) {
    let _ = write!(
        svg,
        "<text x=\"{x:.1}\" y=\"{y:.1}\" font-size=\"{size}\" fill=\"{color}\">{}</text>",
        escape(value)
    );
}
pub(super) fn line(svg: &mut String, x: f64, y: f64, xx: f64, yy: f64, color: &str, opacity: f64) {
    let _ = write!(svg, "<path d=\"M{x:.1} {y:.1}L{xx:.1} {yy:.1}\" fill=\"none\" stroke=\"{color}\" opacity=\"{opacity}\"/>");
}
pub(super) fn heading_band(svg: &mut String, x: f64, y: f64, width: f64, height: f64, p: &Palette) {
    let _ = write!(
        svg,
        "<rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" fill=\"{}\" fill-opacity=\"0.09\"/>",
        p.fg
    );
    line(svg, x, y + height, x + width, y + height, &p.fg, 0.25);
}
pub(super) fn wrap_svg_text(
    renderer: &Bound<'_, PyAny>,
    label: &str,
    width: f64,
    size: i32,
    bold: bool,
) -> PyResult<Vec<String>> {
    let py = renderer.py();
    let byte_array = PyModule::import(py, "qtpy.QtCore")?.getattr("QByteArray")?;
    let weight = if bold { "bold" } else { "normal" };
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in label.split_whitespace() {
        if current.is_empty() {
            current = word.to_owned();
            continue;
        }
        let candidate = format!("{current} {word}");
        // Measure with the SVG renderer so glyph widths and fallback match the capture.
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><text id=\"label\" font-family=\"{FONT_FAMILY}\" font-size=\"{size}\" font-weight=\"{weight}\">{}</text></svg>",
            escape(&candidate)
        );
        let bytes = byte_array.call1((pyo3::types::PyBytes::new(py, svg.as_bytes()),))?;
        renderer.call_method1("load", (bytes,))?;
        let measured: f64 = renderer
            .call_method1("boundsOnElement", ("label",))?
            .call_method0("width")?
            .extract()?;
        if measured > width {
            lines.push(std::mem::replace(&mut current, word.to_owned()));
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    Ok(lines)
}
pub(super) fn number(v: f64, digits: usize, unit: &str) -> String {
    if v.is_finite() {
        format!("{v:.digits$}{unit}")
    } else {
        "N/A".into()
    }
}
pub(super) fn scalar(prof: &Bound<'_, PyAny>, name: &str) -> PyResult<f64> {
    Ok(crate::profile_input::masked_number(
        &prof.getattr(name)?,
        &PyModule::import(prof.py(), "numpy.ma")?,
    )?
    .filter(|v| *v != -9999.)
    .unwrap_or(f64::NAN))
}
