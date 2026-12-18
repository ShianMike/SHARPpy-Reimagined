//! The winter replacement for the severe-weather diagnostic bank.
use super::value_colors::{Scale, ValueColors};
use super::{panels::*, *};
use crate::winter::{diagnostics::WinterDiagnostics, wind_chill, Layer, Level};
use pyo3::intern;
use std::fmt::Write;
use std::sync::{Arc, Mutex};

const HEIGHT: i32 = 430;
const LABEL_SIZE: i32 = 14;
const VALUE_SIZE: i32 = 15;
const THERMAL_DIVIDER: f64 = 380.;
const DGZ_DIVIDER: f64 = 606.;
const THERMAL_RIGHT: f64 = THERMAL_DIVIDER - 10.;
const DGZ_LEFT: f64 = THERMAL_DIVIDER + 10.;
const DGZ_RIGHT: f64 = DGZ_DIVIDER - 10.;
const PBL_LEFT: f64 = DGZ_DIVIDER + 10.;

const FOOTER_PROBE_ID: &str = "fprobe";
const FOOTER_PROBE_TEXT: &str = "DGZ: −12 to −18 °C";
const FOOTER_NOTES: [(f64, f64, f64, &[&str]); 4] = [
    (
        10.,
        THERMAL_RIGHT,
        1.,
        &[
            "Base / top / depth: m AGL; Tw: °C",
            "Tw: warm-layer max / cold-layer min",
            "Energy: signed J/kg below source",
        ],
    ),
    (
        DGZ_LEFT,
        DGZ_RIGHT,
        1.,
        &[
            "DGZ: −12 to −18 °C",
            "Negative omega / OPRH: ascent",
            "SLR: snow at surface only; not a snowfall forecast.",
        ],
    ),
    (
        PBL_LEFT,
        840.,
        0.72,
        &[
            "PBL context: Sczepanski et al. (2024)",
            "Snow squalls: Banacos et al. (2014)",
        ],
    ),
    (
        860.,
        1190.,
        0.72,
        &[
            "Drizzle: Huffman & Norman (1988)",
            "Rauber et al. (2000); McDonough et al. (2004)",
        ],
    ),
];

type FooterColumns = Arc<[Vec<String>; 4]>;

struct CachedFooterLines {
    renderer_cls: Py<PyAny>,
    probe_bits: u64,
    lines: FooterColumns,
}

const FOOTER_WRAP_CACHE_CAP: usize = 8;
static FOOTER_WRAP_CACHE: Mutex<Vec<CachedFooterLines>> = Mutex::new(Vec::new());

fn write_escaped(out: &mut String, s: &str) {
    let bytes = s.as_bytes();
    if !bytes.iter().any(|b| matches!(b, b'&' | b'<' | b'>' | b'"')) {
        out.push_str(s);
        return;
    }
    let mut last = 0;
    for (i, &b) in bytes.iter().enumerate() {
        let entity = match b {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            _ => continue,
        };
        out.push_str(&s[last..i]);
        out.push_str(entity);
        last = i + 1;
    }
    out.push_str(&s[last..]);
}

fn push_text(svg: &mut String, x: f64, y: f64, size: i32, value: &str, color: &str) {
    let _ = write!(
        svg,
        "<text x=\"{x:.1}\" y=\"{y:.1}\" font-size=\"{size}\" fill=\"{color}\">"
    );
    write_escaped(svg, value);
    svg.push_str("</text>");
}

fn heading(svg: &mut String, x: f64, y: f64, label: &str, p: &Palette) {
    svg.push_str("<g font-weight=\"bold\">");
    push_text(svg, x, y, 17, label, &p.fg);
    svg.push_str("</g>");
}

fn row(
    svg: &mut String,
    x: f64,
    right: f64,
    y: f64,
    label: &str,
    (value, color): (&str, &str),
    p: &Palette,
) {
    push_text(svg, x, y, LABEL_SIZE, label, &p.fg);
    let _ = write!(
        svg,
        "<text x=\"{right}\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">"
    );
    write_escaped(svg, value);
    svg.push_str("</text>");
}

fn write_split_row(
    svg: &mut String,
    [x, right, y]: [f64; 3],
    label: &str,
    parts: &[(&str, &str); 3],
    widths: [f64; 2],
    p: &Palette,
) {
    push_text(svg, x, y, LABEL_SIZE, label, &p.fg);
    let mut end = right;
    for (idx, &(value, color)) in parts.iter().enumerate().rev() {
        let _ = write!(
            svg,
            "<text x=\"{end}\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">"
        );
        write_escaped(svg, value);
        svg.push_str("</text>");
        if idx > 0 {
            end -= widths[idx - 1] + 4.;
        }
    }
}
fn wind(u: f64, v: f64) -> String {
    let speed = u.hypot(v);
    if !speed.is_finite() {
        return "N/A".into();
    }
    if speed < 0.5 {
        return "Calm".into();
    }
    let dir = (270. - v.atan2(u).to_degrees()).rem_euclid(360.);
    let compass = [
        "N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW",
        "NW", "NNW",
    ];
    format!(
        "{} {speed:.0} kt",
        compass[(dir / 22.5).round() as usize % 16]
    )
}
fn zero(levels: &[Level], surface: f64) -> String {
    levels.first().map_or_else(
        || {
            if surface.is_finite() {
                "No crossing".into()
            } else {
                "N/A".into()
            }
        },
        |l| format!("{:.0} m · {:.0} hPa", l.z, l.p),
    )
}
fn count(checks: &[Option<bool>]) -> String {
    let known = checks.iter().filter(|x| x.is_some()).count();
    let met = checks.iter().filter(|x| **x == Some(true)).count();
    if known == checks.len() {
        format!("{met}/{} met", checks.len())
    } else {
        format!("{met} met · {} unavailable", checks.len() - known)
    }
}
fn check(
    svg: &mut String,
    y: f64,
    label: &str,
    value: &str,
    state: Option<bool>,
    p: &Palette,
    colors: &ValueColors,
) {
    push_text(svg, 860., y, LABEL_SIZE, label, &p.fg);
    let status = match state {
        Some(true) => "Met",
        Some(false) => "Not met",
        None => "N/A",
    };
    let color = colors.check_color(state);
    let _ = write!(
        svg,
        "<text x=\"1115\" y=\"{y}\" font-size=\"{LABEL_SIZE}\" text-anchor=\"end\" fill=\"{color}\">"
    );
    write_escaped(svg, value);
    let _ = write!(
        svg,
        "</text><text x=\"1190\" y=\"{y}\" font-size=\"{LABEL_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">{status}</text>"
    );
}

fn footer_with_probe(
    svg: &mut String,
    p: &Palette,
    renderer: &Bound<'_, PyAny>,
    premeasured_probe: Option<f64>,
) -> PyResult<()> {
    let py = renderer.py();
    let probe_width = match premeasured_probe {
        Some(w) => w,
        None => {
            let mut probe_svg = canvas(1200, HEIGHT, p);
            let _ = write!(
                probe_svg,
                "<text id=\"{FOOTER_PROBE_ID}\" font-family=\"Space Grotesk\" font-size=\"11\" font-weight=\"normal\">"
            );
            write_escaped(&mut probe_svg, FOOTER_PROBE_TEXT);
            probe_svg.push_str("</text></g></svg>");
            let bytes = PyModule::import(py, intern!(py, "qtpy.QtCore"))?
                .getattr(intern!(py, "QByteArray"))?
                .call1((pyo3::types::PyBytes::new(py, probe_svg.as_bytes()),))?;
            renderer.call_method1(intern!(py, "load"), (bytes,))?;
            renderer
                .call_method1(intern!(py, "boundsOnElement"), (FOOTER_PROBE_ID,))?
                .call_method0(intern!(py, "width"))?
                .extract::<f64>()?
        }
    };
    let probe_bits = probe_width.to_bits();
    let renderer_cls = renderer.get_type().into_any();
    let cls_ptr = renderer_cls.as_ptr();
    let cached = {
        let cache = FOOTER_WRAP_CACHE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cache
            .iter()
            .find(|entry| entry.renderer_cls.as_ptr() == cls_ptr && entry.probe_bits == probe_bits)
            .map(|entry| Arc::clone(&entry.lines))
    };
    let wrapped = match cached {
        Some(lines) => lines,
        None => {
            let size = 11;
            let mut cols: [Vec<String>; 4] = Default::default();
            for (column, &(left, right, _, col_notes)) in FOOTER_NOTES.iter().enumerate() {
                let mut lines = Vec::new();
                for note in col_notes {
                    lines.extend(wrap_svg_text(renderer, note, right - left, size, false)?);
                }
                cols[column] = lines;
            }
            let wrapped = Arc::new(cols);
            let evicted = {
                let mut cache = FOOTER_WRAP_CACHE
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if cache.iter().any(|entry| {
                    entry.renderer_cls.as_ptr() == cls_ptr && entry.probe_bits == probe_bits
                }) {
                    None
                } else {
                    let removed = if cache.len() >= FOOTER_WRAP_CACHE_CAP {
                        Some(cache.remove(0))
                    } else {
                        None
                    };
                    cache.push(CachedFooterLines {
                        renderer_cls: renderer_cls.unbind(),
                        probe_bits,
                        lines: Arc::clone(&wrapped),
                    });
                    removed
                }
            };
            drop(evicted);
            wrapped
        }
    };
    let size = 11;
    for (column, &(left, _, opacity, _)) in FOOTER_NOTES.iter().enumerate() {
        let lines = &wrapped[column];
        // Fill opacity preserves vector glyphs at capture resolution. Each
        // column ends on the same baseline, regardless of its wrapped height.
        let _ = write!(
            svg,
            "<g id=\"winter-footer-{column}\" fill-opacity=\"{opacity}\">"
        );
        let first = f64::from(HEIGHT) - 12. - 18. * (lines.len() - 1) as f64;
        for (i, label) in lines.iter().enumerate() {
            push_text(svg, left, first + i as f64 * 18., size, label, &p.fg);
        }
        svg.push_str("</g>");
    }
    Ok(())
}

#[cfg(test)]
fn footer(svg: &mut String, p: &Palette, renderer: &Bound<'_, PyAny>) -> PyResult<()> {
    footer_with_probe(svg, p, renderer, None)
}

pub(super) fn diagnostics(
    data: &WinterProfile,
    d: &WinterDiagnostics,
    prof: &Bound<'_, PyAny>,
    p: &Palette,
) -> PyResult<String> {
    let py = prof.py();
    let colors = ValueColors::from_palette(py, p)?;
    let value_renderer = PyModule::import(py, intern!(py, "qtpy.QtSvg"))?
        .getattr(intern!(py, "QSvgRenderer"))?
        .call0()?;
    let mut svg = canvas(1200, HEIGHT, p);
    svg.reserve(12_288);
    heading_band(&mut svg, 0., 0., 1200., 34., p);
    heading_band(&mut svg, 850., 169., 350., 34., p);
    // The adjacent height chart owns the right-hand divider. Do not add a
    // second outline beside it when the vector and native panels touch.
    let _ = write!(
        svg,
        "<path d=\"M1199.5 0.5H0.5V{}H1199.5\" fill=\"none\" stroke=\"{}\"/>",
        f64::from(HEIGHT) - 0.5,
        p.fg
    );
    for x in [THERMAL_DIVIDER, DGZ_DIVIDER, 850.] {
        line(&mut svg, x, 0., x, f64::from(HEIGHT), &p.fg, 0.4);
    }
    for (x, title) in [
        (10., "Thermal Layers"),
        (DGZ_LEFT, "Snow Growth · DGZ"),
        (PBL_LEFT, "Cold & PBL"),
        (860., "Freezing Fog"),
    ] {
        heading(&mut svg, x, 23., title, p);
    }
    let sfc = data.levels[0];
    for (y, label, levels, surface) in [
        (56., "Freezing Level (FRZ)", &data.freezing, sfc.t),
        (82., "Wet-Bulb Zero (WB0)", &data.wet_zero, sfc.tw),
    ] {
        row(
            &mut svg,
            10.,
            THERMAL_RIGHT,
            y,
            label,
            (&zero(levels, surface), &p.fg),
            p,
        );
    }
    line(&mut svg, 10., 95., THERMAL_RIGHT, 95., &p.fg, 0.25);
    heading(&mut svg, 10., 117., "Wet-bulb Melting / Refreezing", p);
    // Share right edges between headings and values, leaving wider cells for
    // signed wet-bulb temperatures and energies.
    let numeric_right = [142., 194., 248., 309., THERMAL_RIGHT];
    let _ = write!(
        svg,
        "<g font-size=\"{VALUE_SIZE}\" font-weight=\"bold\"><text x=\"10\" y=\"141\">Layer</text>"
    );
    for (right, label) in numeric_right
        .into_iter()
        .zip(["Base", "Top", "Depth", "Tw", "J/kg"])
    {
        let _ = write!(
            svg,
            "<text x=\"{right}\" y=\"141\" text-anchor=\"end\">{label}</text>"
        );
    }
    svg.push_str("</g>");
    line(&mut svg, 10., 150., THERMAL_RIGHT, 150., &p.fg, 0.25);
    svg.push_str("<g font-weight=\"600\">");
    for (i, layer) in d.thermal.iter().take(8).enumerate() {
        let y = 171. + i as f64 * 24.;
        let warm = layer.energy > 0.;
        let label = match (warm, layer.bottom.z <= 1.) {
            (true, true) => "SFC Warm",
            (false, true) => "SFC Cold",
            (true, false) => "Warm Aloft",
            (false, false) => "Cold Aloft",
        };
        push_text(
            &mut svg,
            10.,
            y,
            LABEL_SIZE,
            label,
            &colors.color(Scale::Energy, layer.energy),
        );
        let depth_scale = if warm {
            Scale::WarmDepth
        } else {
            Scale::ColdDepth
        };
        for (right, value, color) in [
            (numeric_right[0], number(layer.bottom.z, 0, ""), None),
            (numeric_right[1], number(layer.top.z, 0, ""), None),
            (
                numeric_right[2],
                number(layer.depth(), 0, ""),
                Some(colors.color(depth_scale, layer.depth())),
            ),
            (
                numeric_right[3],
                number(layer.extreme, 1, ""),
                Some(colors.color(Scale::Temperature, layer.extreme)),
            ),
            (
                numeric_right[4],
                number(layer.energy, 0, ""),
                Some(colors.color(Scale::Energy, layer.energy)),
            ),
        ] {
            let color = color.as_deref().unwrap_or(&p.fg);
            let _ = write!(
                svg,
                "<text x=\"{right}\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" font-family=\"JetBrains Mono\" text-anchor=\"end\" fill=\"{color}\">"
            );
            write_escaped(&mut svg, &value);
            svg.push_str("</text>");
        }
    }
    svg.push_str("</g>");
    if d.thermal.is_empty() {
        push_text(
            &mut svg,
            10.,
            171.,
            LABEL_SIZE,
            "No source layers / missing data",
            &p.fg,
        );
    }
    if d.thermal.len() > 8 {
        push_text(
            &mut svg,
            10.,
            363.,
            LABEL_SIZE,
            &format!("{} more resolved layers", d.thermal.len() - 8),
            &p.fg,
        );
    }
    let [rh, rhi, omega] = data.dgz_means();
    let dgz_depth = data.dgz.iter().map(Layer::depth).sum::<f64>();
    let bounds = data.dgz.first().map_or_else(
        || "None in profile".into(),
        |l| format!("{:.2}–{:.2} km", l.bottom.z / 1000., l.top.z / 1000.),
    );
    let snow = if d.ptype.is_ascii() {
        d.ptype
            .as_bytes()
            .windows(4)
            .any(|w| w.eq_ignore_ascii_case(b"snow"))
    } else {
        d.ptype.to_lowercase().contains("snow")
    };
    let slr_value = if snow {
        data.snow_ratio().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    };
    let slr = if snow {
        number(slr_value, 1, ":1")
    } else {
        "Not snow".into()
    };
    let column_pw = scalar(prof, "pwat")?;

    // Compute values for all 5 split rows up front so we pay only a single
    // QSvgRenderer.load(...) call across all 10 span measurements + the footer probe.
    let rh_str = number(rh, 0, "%");
    let rh_color = colors.color(Scale::Humidity, rh);
    let rhi_str = number(rhi, 0, "%");
    let rhi_color = colors.color(Scale::Humidity, rhi);

    let sfc_t_str = number(sfc.t, 1, "");
    let sfc_t_color = colors.color(Scale::Temperature, sfc.t);
    let sfc_tw_str = number(sfc.tw, 1, " °C");
    let sfc_tw_color = colors.color(Scale::Temperature, sfc.tw);

    let p_levels: [(f64, String, String, String, String); 3] = [850., 700., 500.].map(|level| {
        let (wind_text, speed, temperature) = data.at_pressure(level).map_or_else(
            || ("N/A".into(), f64::NAN, f64::NAN),
            |l| (wind(l.u, l.v), l.speed(), l.t),
        );
        (
            level,
            wind_text,
            colors.color(Scale::Wind, speed),
            number(temperature, 1, " °C"),
            colors.color(Scale::Temperature, temperature),
        )
    });

    let split_specs: [(&str, &str, &str); 5] = [
        (&rh_str, "/", &rhi_str),
        (&sfc_t_str, "/", &sfc_tw_str),
        (&p_levels[0].1, "·", &p_levels[0].3),
        (&p_levels[1].1, "·", &p_levels[1].3),
        (&p_levels[2].1, "·", &p_levels[2].3),
    ];

    let mut measure = canvas(1200, HEIGHT, p);
    for (row_idx, &(_, mid, right_val)) in split_specs.iter().enumerate() {
        for (part_idx, val) in [(1usize, mid), (2usize, right_val)] {
            let _ = write!(
                measure,
                "<text id=\"sr{row_idx}_{part_idx}\" x=\"0\" y=\"20\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\">"
            );
            write_escaped(&mut measure, val);
            measure.push_str("</text>");
        }
    }
    let _ = write!(
        measure,
        "<text id=\"{FOOTER_PROBE_ID}\" font-family=\"Space Grotesk\" font-size=\"11\" font-weight=\"normal\">"
    );
    write_escaped(&mut measure, FOOTER_PROBE_TEXT);
    measure.push_str("</text></g></svg>");

    let load_name = intern!(py, "load");
    let bounds_name = intern!(py, "boundsOnElement");
    let width_name = intern!(py, "width");
    let bytes = PyModule::import(py, intern!(py, "qtpy.QtCore"))?
        .getattr(intern!(py, "QByteArray"))?
        .call1((pyo3::types::PyBytes::new(py, measure.as_bytes()),))?;
    value_renderer.call_method1(load_name, (bytes,))?;

    let split_ids = [
        [intern!(py, "sr0_1"), intern!(py, "sr0_2")],
        [intern!(py, "sr1_1"), intern!(py, "sr1_2")],
        [intern!(py, "sr2_1"), intern!(py, "sr2_2")],
        [intern!(py, "sr3_1"), intern!(py, "sr3_2")],
        [intern!(py, "sr4_1"), intern!(py, "sr4_2")],
    ];
    let mut split_widths = [[0.0_f64; 2]; 5];
    for (row_idx, ids) in split_ids.iter().enumerate() {
        for (part_idx, &id) in ids.iter().enumerate() {
            split_widths[row_idx][part_idx] = value_renderer
                .call_method1(bounds_name, (id,))?
                .call_method0(width_name)?
                .extract::<f64>()?;
        }
    }
    let footer_probe_width = value_renderer
        .call_method1(bounds_name, (FOOTER_PROBE_ID,))?
        .call_method0(width_name)?
        .extract::<f64>()?;

    let dgz_count_str = if data.dgz.is_empty() {
        "None".to_owned()
    } else {
        format!("{} / {dgz_depth:.0} m", data.dgz.len())
    };
    let dgz_count_color = colors.color(Scale::ColdDepth, dgz_depth);
    let omega_str = number(omega, 1, " µbar/s");
    let omega_color = colors.color(Scale::Omega, omega);
    let dgz_pw_str = number(d.dgz_pw, 3, " in");
    let dgz_pw_color = colors.color(Scale::DgzWater, d.dgz_pw);
    let oprh_str = number(d.oprh, 3, "");
    let oprh_color = colors.color(Scale::Oprh, d.oprh);
    let slr_color = colors.color(Scale::SnowRatio, slr_value);
    let col_pw_str = number(column_pw, 2, " in");
    let col_pw_color = colors.color(Scale::ColumnWater, column_pw);

    for (i, (label, value, color)) in [
        ("Lowest DGZ", bounds.as_str(), p.fg.as_str()),
        (
            "Layers / Depth",
            dgz_count_str.as_str(),
            dgz_count_color.as_str(),
        ),
        ("Omega", omega_str.as_str(), omega_color.as_str()),
        ("DGZ PW", dgz_pw_str.as_str(), dgz_pw_color.as_str()),
        ("OPRH", oprh_str.as_str(), oprh_color.as_str()),
        ("Kuchera SLR", slr.as_str(), slr_color.as_str()),
        ("Column PWAT", col_pw_str.as_str(), col_pw_color.as_str()),
    ]
    .into_iter()
    .enumerate()
    {
        row(
            &mut svg,
            DGZ_LEFT,
            DGZ_RIGHT,
            56. + (i + usize::from(i >= 2)) as f64 * 27.,
            label,
            (value, color),
            p,
        );
    }
    write_split_row(
        &mut svg,
        [DGZ_LEFT, DGZ_RIGHT, 110.],
        "RH / RHi",
        &[
            (rh_str.as_str(), rh_color.as_str()),
            ("/", p.fg.as_str()),
            (rhi_str.as_str(), rhi_color.as_str()),
        ],
        split_widths[0],
        p,
    );

    let wind10 = d.wind10.map_or_else(|| "N/A".into(), |l| wind(l.u, l.v));
    let chill_value = d
        .wind10
        .and_then(|l| wind_chill(sfc.t, l.speed()))
        .unwrap_or(f64::NAN);
    let chill = if chill_value.is_finite() {
        format!("{:.0} °F / {chill_value:.1} °C", chill_value * 1.8 + 32.)
    } else {
        "N/A".into()
    };
    let lapse = d.pbl.map_or(f64::NAN, |l| (sfc.t - l.t) / l.z * 1000.);
    write_split_row(
        &mut svg,
        [PBL_LEFT, 840., 56.],
        "Surface T / TW",
        &[
            (sfc_t_str.as_str(), sfc_t_color.as_str()),
            ("/", p.fg.as_str()),
            (sfc_tw_str.as_str(), sfc_tw_color.as_str()),
        ],
        split_widths[1],
        p,
    );
    let chill_color = colors.color(Scale::WindChill, chill_value);
    let gust_str = number(d.gust, 0, " kt");
    let gust_color = colors.color(Scale::Wind, d.gust);
    let pbl_depth_str = d.pbl.map_or_else(|| "N/A".into(), |l| number(l.z, 0, " m"));
    let lapse_str = number(lapse, 1, " °C/km");
    let lapse_color = colors.color(Scale::LapseRate, lapse);
    let squall_str = number(d.squall, 2, "");
    let squall_color = colors.color(Scale::SnowSquall, d.squall);
    for (i, (label, value, color)) in [
        ("Wind Chill", chill.as_str(), chill_color.as_str()),
        ("PBL Gust", gust_str.as_str(), gust_color.as_str()),
        ("PBL Depth", pbl_depth_str.as_str(), p.fg.as_str()),
        ("PBL Lapse Rate", lapse_str.as_str(), lapse_color.as_str()),
        ("Snow Squall", squall_str.as_str(), squall_color.as_str()),
    ]
    .into_iter()
    .enumerate()
    {
        row(
            &mut svg,
            PBL_LEFT,
            840.,
            80. + i as f64 * 24.,
            label,
            (value, color),
            p,
        );
    }
    line(&mut svg, PBL_LEFT, 191., 840., 191., &p.fg, 0.25);
    heading(&mut svg, PBL_LEFT, 212., "Ground-Relative Winds", p);
    let pbl_wind_str = wind(d.pbl_wind[0], d.pbl_wind[1]);
    let pbl_wind_color = colors.color(Scale::Wind, d.pbl_wind[0].hypot(d.pbl_wind[1]));
    let dgz_wind_str = wind(d.dgz_wind[0], d.dgz_wind[1]);
    let dgz_wind_color = colors.color(Scale::Wind, d.dgz_wind[0].hypot(d.dgz_wind[1]));
    let max_wind_str = number(d.max_wind, 0, " kt");
    let max_wind_color = colors.color(Scale::Wind, d.max_wind);
    let wind10_color = colors.color(Scale::Wind, d.wind10.map_or(f64::NAN, Level::speed));
    for (i, (label, value, color)) in [
        ("10 m (interp.)", wind10.as_str(), wind10_color.as_str()),
        ("PBL Mean", pbl_wind_str.as_str(), pbl_wind_color.as_str()),
        ("DGZ Mean", dgz_wind_str.as_str(), dgz_wind_color.as_str()),
        ("Max 0–2 km", max_wind_str.as_str(), max_wind_color.as_str()),
    ]
    .into_iter()
    .enumerate()
    {
        row(
            &mut svg,
            PBL_LEFT,
            840.,
            233. + i as f64 * 24.,
            label,
            (value, color),
            p,
        );
    }
    for (i, (level, w_txt, w_clr, t_txt, t_clr)) in p_levels.iter().enumerate() {
        write_split_row(
            &mut svg,
            [PBL_LEFT, 840., 329. + i as f64 * 24.],
            &format!("{level:.0} hPa"),
            &[
                (w_txt.as_str(), w_clr.as_str()),
                ("·", p.fg.as_str()),
                (t_txt.as_str(), t_clr.as_str()),
            ],
            split_widths[i + 2],
            p,
        );
    }

    heading(&mut svg, 860., 192., "Freezing Drizzle", p);
    for (y, checks) in [(23., d.fog.as_slice()), (192., d.drizzle.as_slice())] {
        let _ = write!(
            svg,
            "<text x=\"1190\" y=\"{y}\" font-size=\"13\" text-anchor=\"end\">"
        );
        write_escaped(&mut svg, &count(checks));
        svg.push_str("</text>");
    }
    let inv = d.inversion.map_or_else(
        || "N/A".into(),
        |(t, z)| format!("+{t:.1}° / {:.2} km", z / 1000.),
    );
    for (i, (label, value)) in [
        ("Surface T < 0 °C", number(sfc.t, 1, " °C")),
        ("Surface RH ≥ 95%", number(sfc.rh, 0, "%")),
        (
            "10 m Wind ≤ 6 kt",
            d.wind10
                .map_or_else(|| "N/A".into(), |l| number(l.speed(), 0, " kt")),
        ),
        ("SFC Inversion > 0.5 °C", inv),
    ]
    .iter()
    .enumerate()
    {
        check(
            &mut svg,
            56. + i as f64 * 25.,
            label,
            value,
            d.fog[i],
            p,
            &colors,
        );
    }
    svg.push_str("<g fill-opacity=\"0.72\">");
    text(
        &mut svg,
        860.,
        154.,
        11,
        "Fog context: Gultepe et al. (2007)",
        &p.fg,
    );
    svg.push_str("</g>");
    let cloud = d.clouds.iter().find(|l| l.bottom.z <= 2000.);
    for (i, (label, value)) in [
        ("Surface TW ≤ 0 °C", number(sfc.tw, 1, " °C")),
        (
            "Cloud Top > −10 °C",
            cloud.map_or_else(|| "N/A".into(), |l| number(l.top.t, 1, " °C")),
        ),
        ("RHi 1 km Above ≤ 75%", number(d.rh_above, 0, "%")),
        (
            "Cloud Depth ≥ 500 m",
            cloud.map_or_else(|| "N/A".into(), |l| number(l.depth(), 0, " m")),
        ),
        ("In-Cloud Omega < 0", number(d.cloud_omega, 1, " µbar/s")),
    ]
    .iter()
    .enumerate()
    {
        check(
            &mut svg,
            226. + i as f64 * 25.,
            label,
            value,
            d.drizzle[i],
            p,
            &colors,
        );
    }
    row(
        &mut svg,
        860.,
        1190.,
        371.,
        "Icing Screen",
        (
            &format!(
                "{} layers · {:.0} m",
                data.icing.len(),
                data.icing.iter().map(Layer::depth).sum::<f64>().max(0.)
            ),
            &p.fg,
        ),
        p,
    );
    // Context citations describe the ingredients, not calibrated hazard scores.
    footer_with_probe(&mut svg, p, &value_renderer, Some(footer_probe_width))?;
    svg.push_str("</g></svg>");
    Ok(svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the pinned offscreen Qt environment"]
    fn winter_footer_stays_within_its_column_and_bottom_padding() {
        std::env::set_var("QT_QPA_PLATFORM", "offscreen");
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let app_type = PyModule::import(py, "qtpy.QtWidgets")?.getattr("QApplication")?;
            let existing = app_type.call_method0("instance")?;
            let _app = if existing.is_none() {
                app_type.call1((pyo3::types::PyList::empty(py),))?
            } else {
                existing
            };
            let renderer = PyModule::import(py, "qtpy.QtSvg")?
                .getattr("QSvgRenderer")?
                .call0()?;
            let palette = Palette {
                bg: "#000000".into(),
                fg: "#ffffff".into(),
                temp: "#ff0000".into(),
                dew: "#00ff00".into(),
                wet: "#00ffff".into(),
            };
            let mut svg = canvas(1200, HEIGHT, &palette);
            footer(&mut svg, &palette, &renderer)?;
            svg.push_str("</g></svg>");
            let bytes = PyModule::import(py, "qtpy.QtCore")?
                .getattr("QByteArray")?
                .call1((pyo3::types::PyBytes::new(py, svg.as_bytes()),))?;
            assert!(renderer.call_method1("load", (bytes,))?.extract::<bool>()?);
            for (column, (left, right)) in [
                (10., THERMAL_RIGHT),
                (DGZ_LEFT, DGZ_RIGHT),
                (PBL_LEFT, 840.),
                (860., 1190.),
            ]
            .into_iter()
            .enumerate()
            {
                let bounds = renderer
                    .call_method1("boundsOnElement", (format!("winter-footer-{column}"),))?;
                assert!(bounds.call_method0("left")?.extract::<f64>()? >= left - 1.);
                assert!(bounds.call_method0("right")?.extract::<f64>()? <= right + 1.);
                assert!(bounds.call_method0("bottom")?.extract::<f64>()? <= f64::from(HEIGHT) - 5.);
            }
            Ok(())
        })
        .unwrap();
    }

    fn ref_split_row(
        svg: &mut String,
        [x, right, y]: [f64; 3],
        label: &str,
        parts: &[(String, String)],
        p: &Palette,
        renderer: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        text(svg, x, y, LABEL_SIZE, label, &p.fg);
        let mut measure = canvas(1200, HEIGHT, p);
        for (i, (value, _)) in parts.iter().enumerate() {
            let _ = write!(
                measure,
                "<text id=\"part{i}\" x=\"0\" y=\"20\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\">{}</text>",
                escape(value)
            );
        }
        measure.push_str("</g></svg>");
        let py = renderer.py();
        let bytes = PyModule::import(py, "qtpy.QtCore")?
            .getattr("QByteArray")?
            .call1((pyo3::types::PyBytes::new(py, measure.as_bytes()),))?;
        renderer.call_method1("load", (bytes,))?;
        let mut end = right;
        for (i, (value, color)) in parts.iter().enumerate().rev() {
            let _ = write!(
                svg,
                "<text x=\"{end}\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">{}</text>",
                escape(value)
            );
            end -= renderer
                .call_method1("boundsOnElement", (format!("part{i}"),))?
                .call_method0("width")?
                .extract::<f64>()?
                + 4.;
        }
        Ok(())
    }

    fn ref_footer(svg: &mut String, p: &Palette, renderer: &Bound<'_, PyAny>) -> PyResult<()> {
        let size = 11;
        for (column, (left, right, opacity, col_notes)) in FOOTER_NOTES.into_iter().enumerate() {
            let mut lines = Vec::new();
            for note in col_notes {
                lines.extend(wrap_svg_text(renderer, note, right - left, size, false)?);
            }
            let _ = write!(
                svg,
                "<g id=\"winter-footer-{column}\" fill-opacity=\"{opacity}\">"
            );
            let first = f64::from(HEIGHT) - 12. - 18. * (lines.len() - 1) as f64;
            for (i, label) in lines.iter().enumerate() {
                text(svg, left, first + i as f64 * 18., size, label, &p.fg);
            }
            svg.push_str("</g>");
        }
        Ok(())
    }

    fn ref_check(
        svg: &mut String,
        y: f64,
        label: &str,
        value: &str,
        state: Option<bool>,
        p: &Palette,
        colors: &ValueColors,
    ) {
        text(svg, 860., y, LABEL_SIZE, label, &p.fg);
        let status = match state {
            Some(true) => "Met",
            Some(false) => "Not met",
            None => "N/A",
        };
        let color = colors.check_color(state);
        let _ = write!(
            svg,
            "<text x=\"1115\" y=\"{y}\" font-size=\"{LABEL_SIZE}\" text-anchor=\"end\" fill=\"{color}\">{}</text>",
            escape(value)
        );
        let _ = write!(
            svg,
            "<text x=\"1190\" y=\"{y}\" font-size=\"{LABEL_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">{status}</text>"
        );
    }

    fn ref_diagnostics(
        data: &WinterProfile,
        d: &WinterDiagnostics,
        prof: &Bound<'_, PyAny>,
        p: &Palette,
    ) -> PyResult<String> {
        let colors = ValueColors::from_palette(prof.py(), p)?;
        let value_renderer = PyModule::import(prof.py(), "qtpy.QtSvg")?
            .getattr("QSvgRenderer")?
            .call0()?;
        let mut svg = canvas(1200, HEIGHT, p);
        heading_band(&mut svg, 0., 0., 1200., 34., p);
        heading_band(&mut svg, 850., 169., 350., 34., p);
        let _ = write!(
            svg,
            "<path d=\"M1199.5 0.5H0.5V{}H1199.5\" fill=\"none\" stroke=\"{}\"/>",
            f64::from(HEIGHT) - 0.5,
            p.fg
        );
        for x in [THERMAL_DIVIDER, DGZ_DIVIDER, 850.] {
            line(&mut svg, x, 0., x, f64::from(HEIGHT), &p.fg, 0.4);
        }
        for (x, title) in [
            (10., "Thermal Layers"),
            (DGZ_LEFT, "Snow Growth · DGZ"),
            (PBL_LEFT, "Cold & PBL"),
            (860., "Freezing Fog"),
        ] {
            heading(&mut svg, x, 23., title, p);
        }
        let sfc = data.levels[0];
        for (y, label, levels, surface) in [
            (56., "Freezing Level (FRZ)", &data.freezing, sfc.t),
            (82., "Wet-Bulb Zero (WB0)", &data.wet_zero, sfc.tw),
        ] {
            let value = zero(levels, surface);
            text(&mut svg, 10., y, LABEL_SIZE, label, &p.fg);
            let _ = write!(
                svg,
                "<text x=\"{THERMAL_RIGHT}\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{}\">{}</text>",
                p.fg,
                escape(&value)
            );
        }
        line(&mut svg, 10., 95., THERMAL_RIGHT, 95., &p.fg, 0.25);
        heading(&mut svg, 10., 117., "Wet-bulb Melting / Refreezing", p);
        let numeric_right = [142., 194., 248., 309., THERMAL_RIGHT];
        let _ = write!(
            svg,
            "<g font-size=\"{VALUE_SIZE}\" font-weight=\"bold\"><text x=\"10\" y=\"141\">Layer</text>"
        );
        for (right, label) in numeric_right
            .into_iter()
            .zip(["Base", "Top", "Depth", "Tw", "J/kg"])
        {
            let _ = write!(
                svg,
                "<text x=\"{right}\" y=\"141\" text-anchor=\"end\">{label}</text>"
            );
        }
        svg.push_str("</g>");
        line(&mut svg, 10., 150., THERMAL_RIGHT, 150., &p.fg, 0.25);
        svg.push_str("<g font-weight=\"600\">");
        for (i, layer) in d.thermal.iter().take(8).enumerate() {
            let y = 171. + i as f64 * 24.;
            let warm = layer.energy > 0.;
            let label = match (warm, layer.bottom.z <= 1.) {
                (true, true) => "SFC Warm",
                (false, true) => "SFC Cold",
                (true, false) => "Warm Aloft",
                (false, false) => "Cold Aloft",
            };
            text(
                &mut svg,
                10.,
                y,
                LABEL_SIZE,
                label,
                &colors.color(Scale::Energy, layer.energy),
            );
            for (right, (value, color)) in numeric_right.into_iter().zip([
                (number(layer.bottom.z, 0, ""), p.fg.clone()),
                (number(layer.top.z, 0, ""), p.fg.clone()),
                (
                    number(layer.depth(), 0, ""),
                    colors.color(
                        if warm {
                            Scale::WarmDepth
                        } else {
                            Scale::ColdDepth
                        },
                        layer.depth(),
                    ),
                ),
                (
                    number(layer.extreme, 1, ""),
                    colors.color(Scale::Temperature, layer.extreme),
                ),
                (
                    number(layer.energy, 0, ""),
                    colors.color(Scale::Energy, layer.energy),
                ),
            ]) {
                let _ = write!(
                    svg,
                    "<text x=\"{right}\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" font-family=\"JetBrains Mono\" text-anchor=\"end\" fill=\"{color}\">{}</text>",
                    escape(&value)
                );
            }
        }
        svg.push_str("</g>");
        if d.thermal.is_empty() {
            text(
                &mut svg,
                10.,
                171.,
                LABEL_SIZE,
                "No source layers / missing data",
                &p.fg,
            );
        }
        if d.thermal.len() > 8 {
            text(
                &mut svg,
                10.,
                363.,
                LABEL_SIZE,
                &format!("{} more resolved layers", d.thermal.len() - 8),
                &p.fg,
            );
        }
        let [rh, rhi, omega] = data.dgz_means();
        let dgz_depth = data.dgz.iter().map(Layer::depth).sum::<f64>();
        let bounds = data.dgz.first().map_or_else(
            || "None in profile".into(),
            |l| format!("{:.2}–{:.2} km", l.bottom.z / 1000., l.top.z / 1000.),
        );
        let snow = d.ptype.to_lowercase().contains("snow");
        let slr_value = if snow {
            data.snow_ratio().unwrap_or(f64::NAN)
        } else {
            f64::NAN
        };
        let slr = if snow {
            number(slr_value, 1, ":1")
        } else {
            "Not snow".into()
        };
        let column_pw = scalar(prof, "pwat")?;
        let dgz_rows = [
            ("Lowest DGZ", bounds, p.fg.clone()),
            (
                "Layers / Depth",
                if data.dgz.is_empty() {
                    "None".into()
                } else {
                    format!("{} / {dgz_depth:.0} m", data.dgz.len())
                },
                colors.color(Scale::ColdDepth, dgz_depth),
            ),
            (
                "Omega",
                number(omega, 1, " µbar/s"),
                colors.color(Scale::Omega, omega),
            ),
            (
                "DGZ PW",
                number(d.dgz_pw, 3, " in"),
                colors.color(Scale::DgzWater, d.dgz_pw),
            ),
            (
                "OPRH",
                number(d.oprh, 3, ""),
                colors.color(Scale::Oprh, d.oprh),
            ),
            (
                "Kuchera SLR",
                slr,
                colors.color(Scale::SnowRatio, slr_value),
            ),
            (
                "Column PWAT",
                number(column_pw, 2, " in"),
                colors.color(Scale::ColumnWater, column_pw),
            ),
        ];
        for (i, (label, value, color)) in dgz_rows.iter().enumerate() {
            text(
                &mut svg,
                DGZ_LEFT,
                56. + (i + usize::from(i >= 2)) as f64 * 27.,
                LABEL_SIZE,
                label,
                &p.fg,
            );
            let _ = write!(
                svg,
                "<text x=\"{DGZ_RIGHT}\" y=\"{}\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">{}</text>",
                56. + (i + usize::from(i >= 2)) as f64 * 27.,
                escape(value)
            );
        }
        ref_split_row(
            &mut svg,
            [DGZ_LEFT, DGZ_RIGHT, 110.],
            "RH / RHi",
            &[
                (number(rh, 0, "%"), colors.color(Scale::Humidity, rh)),
                ("/".into(), p.fg.clone()),
                (number(rhi, 0, "%"), colors.color(Scale::Humidity, rhi)),
            ],
            p,
            &value_renderer,
        )?;
        let wind10 = d.wind10.map_or_else(|| "N/A".into(), |l| wind(l.u, l.v));
        let chill_value = d
            .wind10
            .and_then(|l| wind_chill(sfc.t, l.speed()))
            .unwrap_or(f64::NAN);
        let chill = if chill_value.is_finite() {
            format!("{:.0} °F / {chill_value:.1} °C", chill_value * 1.8 + 32.)
        } else {
            "N/A".into()
        };
        let lapse = d.pbl.map_or(f64::NAN, |l| (sfc.t - l.t) / l.z * 1000.);
        ref_split_row(
            &mut svg,
            [PBL_LEFT, 840., 56.],
            "Surface T / TW",
            &[
                (
                    number(sfc.t, 1, ""),
                    colors.color(Scale::Temperature, sfc.t),
                ),
                ("/".into(), p.fg.clone()),
                (
                    number(sfc.tw, 1, " °C"),
                    colors.color(Scale::Temperature, sfc.tw),
                ),
            ],
            p,
            &value_renderer,
        )?;
        for (i, (label, value, color)) in [
            (
                "Wind Chill",
                chill,
                colors.color(Scale::WindChill, chill_value),
            ),
            (
                "PBL Gust",
                number(d.gust, 0, " kt"),
                colors.color(Scale::Wind, d.gust),
            ),
            (
                "PBL Depth",
                d.pbl.map_or_else(|| "N/A".into(), |l| number(l.z, 0, " m")),
                p.fg.clone(),
            ),
            (
                "PBL Lapse Rate",
                number(lapse, 1, " °C/km"),
                colors.color(Scale::LapseRate, lapse),
            ),
            (
                "Snow Squall",
                number(d.squall, 2, ""),
                colors.color(Scale::SnowSquall, d.squall),
            ),
        ]
        .iter()
        .enumerate()
        {
            let y = 80. + i as f64 * 24.;
            text(&mut svg, PBL_LEFT, y, LABEL_SIZE, label, &p.fg);
            let _ = write!(
                svg,
                "<text x=\"840\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">{}</text>",
                escape(value)
            );
        }
        line(&mut svg, PBL_LEFT, 191., 840., 191., &p.fg, 0.25);
        heading(&mut svg, PBL_LEFT, 212., "Ground-Relative Winds", p);
        let winds = [
            (
                "10 m (interp.)",
                wind10,
                colors.color(Scale::Wind, d.wind10.map_or(f64::NAN, Level::speed)),
            ),
            (
                "PBL Mean",
                wind(d.pbl_wind[0], d.pbl_wind[1]),
                colors.color(Scale::Wind, d.pbl_wind[0].hypot(d.pbl_wind[1])),
            ),
            (
                "DGZ Mean",
                wind(d.dgz_wind[0], d.dgz_wind[1]),
                colors.color(Scale::Wind, d.dgz_wind[0].hypot(d.dgz_wind[1])),
            ),
            (
                "Max 0–2 km",
                number(d.max_wind, 0, " kt"),
                colors.color(Scale::Wind, d.max_wind),
            ),
        ];
        for (i, (label, value, color)) in winds.iter().enumerate() {
            let y = 233. + i as f64 * 24.;
            text(&mut svg, PBL_LEFT, y, LABEL_SIZE, label, &p.fg);
            let _ = write!(
                svg,
                "<text x=\"840\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">{}</text>",
                escape(value)
            );
        }
        for (i, level) in [850., 700., 500.].into_iter().enumerate() {
            let (wind_text, speed, temperature) = data.at_pressure(level).map_or_else(
                || ("N/A".into(), f64::NAN, f64::NAN),
                |l| (wind(l.u, l.v), l.speed(), l.t),
            );
            ref_split_row(
                &mut svg,
                [PBL_LEFT, 840., 329. + i as f64 * 24.],
                &format!("{level:.0} hPa"),
                &[
                    (wind_text, colors.color(Scale::Wind, speed)),
                    ("·".into(), p.fg.clone()),
                    (
                        number(temperature, 1, " °C"),
                        colors.color(Scale::Temperature, temperature),
                    ),
                ],
                p,
                &value_renderer,
            )?;
        }
        heading(&mut svg, 860., 192., "Freezing Drizzle", p);
        for (y, checks) in [(23., d.fog.as_slice()), (192., d.drizzle.as_slice())] {
            let _ = write!(
                svg,
                "<text x=\"1190\" y=\"{y}\" font-size=\"13\" text-anchor=\"end\">{}</text>",
                escape(&count(checks))
            );
        }
        let inv = d.inversion.map_or_else(
            || "N/A".into(),
            |(t, z)| format!("+{t:.1}° / {:.2} km", z / 1000.),
        );
        for (i, (label, value)) in [
            ("Surface T < 0 °C", number(sfc.t, 1, " °C")),
            ("Surface RH ≥ 95%", number(sfc.rh, 0, "%")),
            (
                "10 m Wind ≤ 6 kt",
                d.wind10
                    .map_or_else(|| "N/A".into(), |l| number(l.speed(), 0, " kt")),
            ),
            ("SFC Inversion > 0.5 °C", inv),
        ]
        .iter()
        .enumerate()
        {
            ref_check(
                &mut svg,
                56. + i as f64 * 25.,
                label,
                value,
                d.fog[i],
                p,
                &colors,
            );
        }
        svg.push_str("<g fill-opacity=\"0.72\">");
        text(
            &mut svg,
            860.,
            154.,
            11,
            "Fog context: Gultepe et al. (2007)",
            &p.fg,
        );
        svg.push_str("</g>");
        let cloud = d.clouds.iter().find(|l| l.bottom.z <= 2000.);
        for (i, (label, value)) in [
            ("Surface TW ≤ 0 °C", number(sfc.tw, 1, " °C")),
            (
                "Cloud Top > −10 °C",
                cloud.map_or_else(|| "N/A".into(), |l| number(l.top.t, 1, " °C")),
            ),
            ("RHi 1 km Above ≤ 75%", number(d.rh_above, 0, "%")),
            (
                "Cloud Depth ≥ 500 m",
                cloud.map_or_else(|| "N/A".into(), |l| number(l.depth(), 0, " m")),
            ),
            ("In-Cloud Omega < 0", number(d.cloud_omega, 1, " µbar/s")),
        ]
        .iter()
        .enumerate()
        {
            ref_check(
                &mut svg,
                226. + i as f64 * 25.,
                label,
                value,
                d.drizzle[i],
                p,
                &colors,
            );
        }
        text(&mut svg, 860., 371., LABEL_SIZE, "Icing Screen", &p.fg);
        let _ = write!(
            svg,
            "<text x=\"1190\" y=\"371\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{}\">{}</text>",
            p.fg,
            escape(&format!(
                "{} layers · {:.0} m",
                data.icing.len(),
                data.icing.iter().map(Layer::depth).sum::<f64>().max(0.)
            ))
        );
        ref_footer(&mut svg, p, &value_renderer)?;
        svg.push_str("</g></svg>");
        Ok(svg)
    }

    #[test]
    fn write_escaped_and_diagnostics_match_reference_svg_byte_for_byte() {
        for raw in [
            "",
            "plain ASCII 123",
            "Snow · 10 °C",
            "a & b < c > d \"e\" &\"<>",
            "prefix−12 °C & suffix\"",
        ] {
            let mut buf = String::new();
            write_escaped(&mut buf, raw);
            assert_eq!(buf, escape(raw));
        }

        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let setup = PyModule::from_code(
                py,
                pyo3::ffi::c_str!(
                    r##"
import re
import sys
import types

def with_mock_qt(fn):
    import sharpmod.viz.colors  # load real color helper before patching sys.modules["qtpy"]
    saved = {
        k: sys.modules.get(k)
        for k in ("qtpy", "qtpy.QtSvg", "qtpy.QtCore", "qtpy.QtGui")
    }
    try:
        load_counts = [0]
        scale_box = [7.0]

        class MockRect:
            def __init__(self, w): self._w = w
            def width(self): return self._w

        class MockByteArray:
            def __init__(self, raw): self.data = bytes(raw)

        class MockRenderer:
            def __init__(self):
                self._widths = {}
            def load(self, ba):
                load_counts[0] += 1
                self._widths = {}
                text = ba.data.decode("utf-8")
                for eid, body in re.findall(r'<text[^>]*\sid="([^"]+)"[^>]*>([^<]*)</text>', text):
                    self._widths[eid] = float(len(body)) * scale_box[0]
                return True
            def boundsOnElement(self, eid):
                return MockRect(self._widths[eid])

        class MockColor:
            def __init__(self, spec):
                s = str(spec).lstrip("#")
                if len(s) == 6:
                    self._rgb = (int(s[0:2], 16), int(s[2:4], 16), int(s[4:6], 16))
                else:
                    self._rgb = (255, 255, 255)
            def red(self): return self._rgb[0]
            def green(self): return self._rgb[1]
            def blue(self): return self._rgb[2]

        qtpy = types.ModuleType("qtpy")
        svg_mod = types.ModuleType("qtpy.QtSvg")
        core_mod = types.ModuleType("qtpy.QtCore")
        gui_mod = types.ModuleType("qtpy.QtGui")
        svg_mod.QSvgRenderer = MockRenderer
        core_mod.QByteArray = MockByteArray
        gui_mod.QColor = MockColor
        qtpy.QtSvg = svg_mod
        qtpy.QtCore = core_mod
        qtpy.QtGui = gui_mod
        sys.modules["qtpy"] = qtpy
        sys.modules["qtpy.QtSvg"] = svg_mod
        sys.modules["qtpy.QtCore"] = core_mod
        sys.modules["qtpy.QtGui"] = gui_mod

        class MockRenderer2(MockRenderer):
            pass

        prof = types.SimpleNamespace(pwat=0.85)
        return fn(prof, load_counts, scale_box, svg_mod, MockRenderer2)
    finally:
        for k, v in saved.items():
            if v is None:
                sys.modules.pop(k, None)
            else:
                sys.modules[k] = v
"##
                ),
                pyo3::ffi::c_str!("winter_tables_mock.py"),
                pyo3::ffi::c_str!("winter_tables_mock"),
            )?;

            let checker = pyo3::types::PyCFunction::new_closure(
                py,
                Some(c"check_tables"),
                None,
                |args: &Bound<'_, pyo3::types::PyTuple>, _| -> PyResult<Py<PyAny>> {
                    let py = args.py();
                    let prof = args.get_item(0)?;
                    let load_counts = args.get_item(1)?;
                    let scale_box = args.get_item(2)?;
                    let svg_mod = args.get_item(3)?;
                    let mock2 = args.get_item(4)?;

                    let n = 12usize;
                    let cols = vec![
                        (0..n).map(|i| 1000.0 - i as f64 * 45.0).collect::<Vec<_>>(),
                        (0..n).map(|i| 100.0 + i as f64 * 450.0).collect::<Vec<_>>(),
                        vec![
                            2.0, 1.5, 0.5, -1.0, -4.0, -10.0, -14.0, -16.0, -18.5, -22.0, -28.0,
                            -35.0,
                        ],
                        vec![
                            0.5, 0.2, -0.5, -2.0, -5.0, -11.0, -14.5, -16.5, -19.5, -24.0, -31.0,
                            -39.0,
                        ],
                        vec![
                            1.2, 0.8, 0.0, -1.5, -4.5, -10.5, -14.2, -16.2, -19.0, -23.0, -29.5,
                            -37.0,
                        ],
                        vec![
                            0.0, -0.5, -1.0, -1.5, -2.0, -2.5, -3.0, -2.5, -2.0, -1.5, -1.0, -0.5,
                        ],
                        vec![
                            2.0, 4.0, 6.0, 8.0, 10.0, 14.0, 18.0, 22.0, 26.0, 30.0, 35.0, 40.0,
                        ],
                        vec![
                            3.0, 5.0, 7.0, 9.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 18.0, 20.0,
                        ],
                    ];
                    let data = WinterProfile::new(&cols, 0, -9999.0).unwrap();
                    let mut diag = data.diagnostics(500.0);
                    // Force > 8 thermal layers to exercise overflow text and XML-safe rendering.
                    let template_layer = diag
                        .thermal
                        .first()
                        .or_else(|| data.icing.first())
                        .or_else(|| data.dgz.first())
                        .cloned()
                        .unwrap();
                    diag.thermal = vec![template_layer; 10];
                    let palette = Palette {
                        bg: "#10141c".into(),
                        fg: "#f0f4f8".into(),
                        temp: "#ff5555".into(),
                        dew: "#55ff88".into(),
                        wet: "#55ddff".into(),
                    };

                    // First call (cache miss populates FOOTER_WRAP_CACHE for MockRenderer).
                    let opt1 = diagnostics(&data, &diag, &prof, &palette)?;
                    let expected1 = ref_diagnostics(&data, &diag, &prof, &palette)?;
                    assert_eq!(opt1, expected1);

                    // Second call at same scale & class hits cache: exact 1 load call!
                    load_counts.set_item(0, 0usize)?;
                    let opt2 = diagnostics(&data, &diag, &prof, &palette)?;
                    assert_eq!(load_counts.get_item(0)?.extract::<usize>()?, 1);
                    assert_eq!(opt2, expected1);

                    // Empty thermal + non-snow + NaN surface pwat + wide font scale (cache miss).
                    scale_box.set_item(0, 9.5_f64)?;
                    diag.thermal.clear();
                    diag.ptype = "Rain / Freezing Rain";
                    prof.setattr("pwat", f64::NAN)?;
                    let opt3 = diagnostics(&data, &diag, &prof, &palette)?;
                    let expected3 = ref_diagnostics(&data, &diag, &prof, &palette)?;
                    assert_eq!(opt3, expected3);

                    // Distinct MockRenderer2 class at same scale must miss cache cleanly, then hit.
                    svg_mod.setattr("QSvgRenderer", mock2)?;
                    load_counts.set_item(0, 0usize)?;
                    let opt4 = diagnostics(&data, &diag, &prof, &palette)?;
                    assert!(load_counts.get_item(0)?.extract::<usize>()? > 1);
                    assert_eq!(opt4, expected3);

                    load_counts.set_item(0, 0usize)?;
                    let opt5 = diagnostics(&data, &diag, &prof, &palette)?;
                    assert_eq!(load_counts.get_item(0)?.extract::<usize>()?, 1);
                    assert_eq!(opt5, expected3);
                    Ok(py.None())
                },
            )?;
            setup.getattr("with_mock_qt")?.call1((checker,))?;
            Ok(())
        })
        .unwrap();
    }
}
