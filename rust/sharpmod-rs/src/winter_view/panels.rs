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
pub(super) fn write_escaped(out: &mut String, s: &str) {
    let mut last = 0;
    for (idx, b) in s.bytes().enumerate() {
        let replacement = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            _ => continue,
        };
        if idx > last {
            out.push_str(&s[last..idx]);
        }
        out.push_str(replacement);
        last = idx + 1;
    }
    if last < s.len() {
        out.push_str(&s[last..]);
    }
}

pub(super) fn escape(s: &str) -> String {
    if !s.bytes().any(|b| matches!(b, b'&' | b'<' | b'>' | b'"')) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len() + 8);
    write_escaped(&mut out, s);
    out
}
pub(super) fn canvas(w: i32, h: i32, p: &Palette) -> String {
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\" fill=\"{}\"/><g font-family=\"{FONT_FAMILY}\" fill=\"{}\">", p.bg, p.fg)
}
pub(super) fn text(svg: &mut String, x: f64, y: f64, size: i32, value: &str, color: &str) {
    let _ = write!(
        svg,
        "<text x=\"{x:.1}\" y=\"{y:.1}\" font-size=\"{size}\" fill=\"{color}\">"
    );
    write_escaped(svg, value);
    svg.push_str("</text>");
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
    let mut svg = String::with_capacity(192);
    for word in label.split_whitespace() {
        if current.is_empty() {
            current = word.to_owned();
            continue;
        }
        let prev_len = current.len();
        current.push(' ');
        current.push_str(word);
        // Measure with the SVG renderer so glyph widths and fallback match the capture.
        svg.clear();
        let _ = write!(
            svg,
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><text id=\"label\" font-family=\"{FONT_FAMILY}\" font-size=\"{size}\" font-weight=\"{weight}\">"
        );
        write_escaped(&mut svg, &current);
        svg.push_str("</text></svg>");
        let bytes = byte_array.call1((pyo3::types::PyBytes::new(py, svg.as_bytes()),))?;
        renderer.call_method1("load", (bytes,))?;
        let measured: f64 = renderer
            .call_method1("boundsOnElement", ("label",))?
            .call_method0("width")?
            .extract()?;
        if measured > width {
            current.truncate(prev_len);
            lines.push(std::mem::replace(&mut current, word.to_owned()));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_and_text_preserve_utf8_and_xml_entities() {
        for raw in [
            "",
            "Plain ASCII label 123",
            "θe (°C) / 0-3 km SRH",
            "θe & °C < 0",
            "A & B < C > \"D\"",
            "&<>\"mix θ",
        ] {
            let expected = raw
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;");
            assert_eq!(escape(raw), expected);

            let mut svg_new = String::new();
            text(&mut svg_new, 12.5, 34.0, 14, raw, "#ffffff");
            let svg_old = format!(
                "<text x=\"12.5\" y=\"34.0\" font-size=\"14\" fill=\"#ffffff\">{expected}</text>"
            );
            assert_eq!(svg_new, svg_old);
        }
    }

    #[test]
    fn wrap_svg_text_wraps_on_width_and_reuses_svg_buffer() {
        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let locals = PyDict::new(py);
            py.run(
                pyo3::ffi::c_str!(
                    r#"
import html, sys, types
class Bounds:
    def __init__(self, width):
        self._width = width
    def width(self):
        return self._width
class Renderer:
    def __init__(self):
        self.loaded = []
    def load(self, data):
        svg = bytes(data).decode("utf-8")
        self.loaded.append(svg)
        start = svg.index(">", svg.index("<text ")) + 1
        end = svg.index("</text>")
        self._text = html.unescape(svg[start:end])
    def boundsOnElement(self, elem):
        assert elem == "label"
        return Bounds(float(len(self._text) * 10))
fake_core = types.ModuleType("qtpy.QtCore")
fake_core.QByteArray = bytes
fake_qtpy = types.ModuleType("qtpy")
fake_qtpy.QtCore = fake_core
saved = {name: sys.modules.get(name) for name in ("qtpy", "qtpy.QtCore")}
sys.modules["qtpy"] = fake_qtpy
sys.modules["qtpy.QtCore"] = fake_core
renderer = Renderer()
loaded = renderer.loaded
"#
                ),
                Some(&locals),
                Some(&locals),
            )?;
            let call_res = wrap_svg_text(
                &locals.get_item("renderer")?.unwrap(),
                "alpha beta & <gamma> delta",
                140.0,
                11,
                true,
            );
            py.run(
                pyo3::ffi::c_str!(
                    r#"
for name, prev in saved.items():
    if prev is None:
        sys.modules.pop(name, None)
    else:
        sys.modules[name] = prev
"#
                ),
                Some(&locals),
                Some(&locals),
            )?;
            let lines = call_res?;
            assert_eq!(lines, vec!["alpha beta &", "<gamma> delta"]);
            let loaded: Vec<String> = locals.get_item("loaded")?.unwrap().extract()?;
            assert_eq!(loaded.len(), 4);
            assert!(loaded[0].contains(">alpha beta<"));
            assert!(loaded[1].contains(">alpha beta &amp;<"));
            assert!(loaded[2].contains(">alpha beta &amp; &lt;gamma&gt;<"));
            assert!(loaded[3].contains(">&lt;gamma&gt; delta<"));
            Ok(())
        })
        .unwrap();
    }
}
