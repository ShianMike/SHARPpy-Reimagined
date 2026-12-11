//! The winter replacement for the severe-weather diagnostic bank.
use super::value_colors::{Scale, ValueColors};
use super::{panels::*, *};
use crate::winter::{diagnostics::WinterDiagnostics, wind_chill, Layer, Level};
use std::fmt::Write;

const HEIGHT: i32 = 430;
const LABEL_SIZE: i32 = 14;
const VALUE_SIZE: i32 = 15;
const THERMAL_DIVIDER: f64 = 380.;
const DGZ_DIVIDER: f64 = 606.;
const THERMAL_RIGHT: f64 = THERMAL_DIVIDER - 10.;
const DGZ_LEFT: f64 = THERMAL_DIVIDER + 10.;
const DGZ_RIGHT: f64 = DGZ_DIVIDER - 10.;
const PBL_LEFT: f64 = DGZ_DIVIDER + 10.;

fn heading(svg: &mut String, x: f64, y: f64, label: &str, p: &Palette) {
    svg.push_str("<g font-weight=\"bold\">");
    text(svg, x, y, 17, label, &p.fg);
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
    text(svg, x, y, LABEL_SIZE, label, &p.fg);
    let _ = write!(svg, "<text x=\"{right}\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">{}</text>", escape(value));
}
fn split_row(
    svg: &mut String,
    [x, right, y]: [f64; 3],
    label: &str,
    parts: &[(String, String)],
    p: &Palette,
    renderer: &Bound<'_, PyAny>,
) -> PyResult<()> {
    text(svg, x, y, LABEL_SIZE, label, &p.fg);
    // Qt's SVG renderer collapses whitespace at colored span boundaries.
    // Measure with that renderer too, so font fallback and weight match the
    // captured image. Keep an explicit gap on both sides of each separator.
    let mut measure = canvas(1200, HEIGHT, p);
    for (i, (value, _)) in parts.iter().enumerate() {
        let _ = write!(measure, "<text id=\"part{i}\" x=\"0\" y=\"20\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\">{}</text>", escape(value));
    }
    measure.push_str("</g></svg>");
    let py = renderer.py();
    let bytes = PyModule::import(py, "qtpy.QtCore")?
        .getattr("QByteArray")?
        .call1((pyo3::types::PyBytes::new(py, measure.as_bytes()),))?;
    renderer.call_method1("load", (bytes,))?;
    let mut end = right;
    for (i, (value, color)) in parts.iter().enumerate().rev() {
        let _ = write!(svg, "<text x=\"{end}\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">{}</text>", escape(value));
        end -= renderer
            .call_method1("boundsOnElement", (format!("part{i}"),))?
            .call_method0("width")?
            .extract::<f64>()?
            + 4.;
    }
    Ok(())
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
    text(svg, 860., y, LABEL_SIZE, label, &p.fg);
    let status = match state {
        Some(true) => "Met",
        Some(false) => "Not met",
        None => "N/A",
    };
    let color = colors.check_color(state);
    let _ = write!(svg, "<text x=\"1115\" y=\"{y}\" font-size=\"{LABEL_SIZE}\" text-anchor=\"end\" fill=\"{color}\">{}</text>", escape(value));
    let _ = write!(svg, "<text x=\"1190\" y=\"{y}\" font-size=\"{LABEL_SIZE}\" text-anchor=\"end\" font-weight=\"600\" fill=\"{color}\">{status}</text>");
}

fn footer(svg: &mut String, p: &Palette, renderer: &Bound<'_, PyAny>) -> PyResult<()> {
    let notes: [(f64, f64, f64, &[&str]); 4] = [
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
    let size = 11;
    for (column, (left, right, opacity, notes)) in notes.into_iter().enumerate() {
        let mut lines = Vec::new();
        for note in notes {
            lines.extend(wrap_svg_text(renderer, note, right - left, size, false)?);
        }
        // Fill opacity preserves vector glyphs at capture resolution. Each
        // column ends on the same baseline, regardless of its wrapped height.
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

pub(super) fn diagnostics(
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
            let _ = write!(svg, "<text x=\"{right}\" y=\"{y}\" font-size=\"{VALUE_SIZE}\" font-family=\"JetBrains Mono\" text-anchor=\"end\" fill=\"{color}\">{}</text>", escape(&value));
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
    split_row(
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
    split_row(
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
    for (i, level) in [850., 700., 500.].into_iter().enumerate() {
        let (wind_text, speed, temperature) = data.at_pressure(level).map_or_else(
            || ("N/A".into(), f64::NAN, f64::NAN),
            |l| (wind(l.u, l.v), l.speed(), l.t),
        );
        split_row(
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
    footer(&mut svg, p, &value_renderer)?;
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
}
