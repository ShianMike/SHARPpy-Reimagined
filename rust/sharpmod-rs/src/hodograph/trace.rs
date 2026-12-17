use crate::profile_input::column;
use pyo3::prelude::*;

const BAND_HEIGHTS: [f64; 4] = [500., 3000., 6000., 9000.];

#[derive(Clone, Copy, Debug)]
pub(super) struct WindLevel {
    pub pressure: f64,
    pub height: f64,
    pub wind: [f64; 2],
}

fn clip_at_pressure(levels: impl IntoIterator<Item = WindLevel>, top: u16) -> Vec<WindLevel> {
    let top = f64::from(top);
    let iter = levels.into_iter();
    let (lower, upper) = iter.size_hint();
    let mut trace: Vec<WindLevel> = Vec::with_capacity(upper.unwrap_or(lower));
    for level in iter {
        if level.pressure >= top {
            trace.push(level);
            if level.pressure == top {
                break;
            }
        } else {
            if let Some(previous) = trace.last() {
                let fraction = (top.ln() - previous.pressure.ln())
                    / (level.pressure.ln() - previous.pressure.ln());
                trace.push(WindLevel {
                    pressure: top,
                    height: previous.height + fraction * (level.height - previous.height),
                    wind: interpolate(previous.wind, level.wind, fraction),
                });
            }
            break;
        }
    }
    trace
}

pub(super) fn profile_trace(prof: &Bound<'_, PyAny>, top: u16) -> PyResult<Vec<WindLevel>> {
    let prepare =
        PyModule::import(prof.py(), "sharpmod.backends._common")?.getattr("prepare_1d")?;
    let [pressure, height, u, v] =
        ["pres", "hght", "u", "v"].map(|name| column(&prepare, &prof.getattr(name)?, name));
    let (pressure, height, u, v) = (pressure?, height?, u?, v?);
    let surface: usize = prof.getattr("sfc")?.extract()?;
    let Some(&surface_height) = height.get(surface) else {
        return Ok(Vec::new());
    };
    let levels = pressure
        .into_iter()
        .zip(height)
        .zip(u.into_iter().zip(v))
        .skip(surface)
        .filter_map(|((pressure, height), (u, v))| {
            let height = height - surface_height;
            (pressure.is_finite()
                && pressure > 0.
                && height.is_finite()
                && u.is_finite()
                && v.is_finite())
            .then_some(WindLevel {
                pressure,
                height,
                wind: [u, v],
            })
        });
    Ok(clip_at_pressure(levels, top))
}

fn interpolate(a: [f64; 2], b: [f64; 2], fraction: f64) -> [f64; 2] {
    [
        a[0] + fraction * (b[0] - a[0]),
        a[1] + fraction * (b[1] - a[1]),
    ]
}

fn band_paths(levels: &[WindLevel]) -> Vec<(usize, Vec<[f64; 2]>)> {
    let mut paths: Vec<(usize, Vec<[f64; 2]>)> = Vec::with_capacity(5);
    for pair in levels.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (lo, hi) = if a.height <= b.height {
            (a.height, b.height)
        } else {
            (b.height, a.height)
        };
        let mut stops = [(0.0_f64, [0.0_f64; 2]); 5];
        let mut stop_count = 0usize;
        if a.height <= b.height {
            for &height in &BAND_HEIGHTS {
                if lo < height && height < hi {
                    stops[stop_count] = (
                        height,
                        interpolate(a.wind, b.wind, (height - a.height) / (b.height - a.height)),
                    );
                    stop_count += 1;
                }
            }
        } else {
            for &height in BAND_HEIGHTS.iter().rev() {
                if lo < height && height < hi {
                    stops[stop_count] = (
                        height,
                        interpolate(a.wind, b.wind, (height - a.height) / (b.height - a.height)),
                    );
                    stop_count += 1;
                }
            }
        }
        stops[stop_count] = (b.height, b.wind);
        stop_count += 1;
        let (mut start_height, mut start) = (a.height, a.wind);
        for &(height, end) in &stops[..stop_count] {
            let band =
                BAND_HEIGHTS.partition_point(|boundary| *boundary <= (start_height + height) * 0.5);
            if let Some((_, path)) = paths.last_mut().filter(|(last_band, _)| *last_band == band) {
                path.push(end);
            } else {
                let mut segment = Vec::with_capacity(16);
                segment.push(start);
                segment.push(end);
                paths.push((band, segment));
            }
            (start_height, start) = (height, end);
        }
    }
    paths
}

#[pyfunction]
pub(super) fn draw_hodograph_trace(
    hodo: &Bound<'_, PyAny>,
    painter: &Bound<'_, PyAny>,
    prof: &Bound<'_, PyAny>,
    colors: &Bound<'_, PyAny>,
    low_color: &Bound<'_, PyAny>,
    width: u16,
) -> PyResult<()> {
    let py = hodo.py();
    let settings = super::style(hodo)?;
    let trace = profile_trace(prof, settings.top_pressure)?;
    if prof.is(&hodo.getattr(pyo3::intern!(py, "prof"))?) {
        hodo.setattr(
            pyo3::intern!(py, "_sharpmod_hodo_top_height"),
            trace.last().map_or(f64::NEG_INFINITY, |point| point.height),
        )?;
    }
    let uv_to_pix = pyo3::intern!(py, "uv_to_pix");
    let origin: (f64, f64) = hodo.call_method1(uv_to_pix, (0., 0.))?.extract()?;
    let step: (f64, f64) = hodo.call_method1(uv_to_pix, (1., 1.))?.extract()?;
    let gui = PyModule::import(py, "qtpy.QtGui")?;
    let path_class = gui.getattr(pyo3::intern!(py, "QPainterPath"))?;
    let pen_class = gui.getattr(pyo3::intern!(py, "QPen"))?;
    let set_pen = pyo3::intern!(py, "setPen");
    let move_to = pyo3::intern!(py, "moveTo");
    let line_to = pyo3::intern!(py, "lineTo");
    let draw_path = pyo3::intern!(py, "drawPath");
    for (band, winds) in band_paths(&trace) {
        let color = if band == 0 {
            low_color.clone()
        } else {
            colors.get_item(band - 1)?
        };
        let pen = pen_class.call1((color, width))?;
        painter.call_method1(set_pen, (pen,))?;
        let path = path_class.call0()?;
        for (index, [u, v]) in winds.into_iter().enumerate() {
            let x = origin.0 + u * (step.0 - origin.0);
            let y = origin.1 + v * (step.1 - origin.1);
            path.call_method1(if index == 0 { move_to } else { line_to }, (x, y))?;
        }
        painter.call_method1(draw_path, (path,))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_caps_interpolate_in_log_pressure_and_stop_at_available_data() {
        let point = |pressure, height, u| WindLevel {
            pressure,
            height,
            wind: [u, 0.],
        };
        let levels = [
            point(1000., 0., 10.),
            point(225., 11_000., 20.),
            point(100., 16_000., 80.),
        ];
        let default = clip_at_pressure(levels, 150);
        let top = default.last().unwrap();
        assert_eq!(top.pressure, 150.);
        assert!((top.wind[0] - 50.).abs() < 1e-10);
        assert!((top.height - 13_500.).abs() < 1e-10);
        assert!(clip_at_pressure(levels, 200).last().unwrap().wind[0] < 50.);
        assert_eq!(clip_at_pressure(levels, 100).len(), 3);
        assert_eq!(
            clip_at_pressure(levels[..2].iter().copied(), 100)
                .last()
                .unwrap()
                .pressure,
            225.
        );
    }

    #[test]
    fn height_colors_share_boundary_points_and_the_upper_band_continues_past_12_km() {
        let levels = [
            WindLevel {
                pressure: 1000.,
                height: 0.,
                wind: [0., 0.],
            },
            WindLevel {
                pressure: 150.,
                height: 15_000.,
                wind: [150., 0.],
            },
        ];
        let paths = band_paths(&levels);
        assert_eq!(paths.len(), 5);
        assert_eq!(paths[0], (0, vec![[0., 0.], [5., 0.]]));
        assert_eq!(paths[1], (1, vec![[5., 0.], [30., 0.]]));
        assert_eq!(paths[4], (4, vec![[90., 0.], [150., 0.]]));
    }

    #[test]
    fn descending_height_segments_cross_bands_in_reverse_and_merge_continuations() {
        let levels = [
            WindLevel {
                pressure: 1000.,
                height: 0.,
                wind: [0., 0.],
            },
            WindLevel {
                pressure: 500.,
                height: 4_000.,
                wind: [40., 0.],
            },
            WindLevel {
                pressure: 600.,
                height: 200.,
                wind: [2., 38.],
            },
            WindLevel {
                pressure: 700.,
                height: 100.,
                wind: [1., 39.],
            },
        ];
        let paths = band_paths(&levels);
        assert_eq!(paths.len(), 5);
        assert_eq!(paths[0].0, 0);
        assert_eq!(paths[1].0, 1);
        assert_eq!(paths[2].0, 2);
        assert_eq!(paths[3].0, 1);
        assert_eq!(paths[1], (1, vec![[5., 0.], [30., 0.]]));
        assert_eq!(paths[2], (2, vec![[30., 0.], [40., 0.], [30., 10.]]));
        assert_eq!(paths[3], (1, vec![[30., 10.], [5., 35.]]));
        assert_eq!(paths[4], (0, vec![[5., 35.], [2., 38.], [1., 39.]]));
    }
}
