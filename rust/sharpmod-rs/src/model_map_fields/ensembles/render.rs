use super::{
    parameters::{
        Product,
        Variable::{self, *},
    },
    projection, Model, Selection,
};
use crate::{
    bridge_protocol_rules::bridge_format_iso_utc,
    grib::{
        ensemble_grid::Grid,
        humidity::{
            bounded_dewpoint_from_rh, dewpoint_from_specific_humidity,
            relative_humidity_from_specific,
        },
    },
    map_diagnostics::{eval_lapse, eval_theta_e},
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use numpy::{
    ndarray::{Array2, Zip},
    IntoPyArray,
};
use pyo3::{prelude::*, types::PyDict};
use sharpmod_weather::{hgt500_climatology as climate, model_http::Error};
use std::collections::HashMap;

mod pearp;

type Plane = Array2<f32>;
const KNOTS: f32 = 1.9438445;

struct Wind {
    width: usize,
    height: usize,
    packed: Vec<u16>,
}

pub(super) struct Frame {
    pub values: Plane,
    thickness: Option<Plane>,
    contour: Option<(Plane, &'static str, f64)>,
    wind: Option<Wind>,
}

impl Frame {
    pub(super) fn contours(
        &self,
        py: Python<'_>,
        key: &str,
        selection: Selection,
    ) -> PyResult<Option<Py<PyAny>>> {
        if self.contour.is_none() && self.wind.is_none() {
            return Ok(None);
        }
        let bounds = selection.model.domain().1;
        let wind = if let Some(w) = &self.wind {
            let row = PyDict::new(py);
            let extent = PyDict::new(py);
            for (name, value) in [
                ("west", bounds.0),
                ("east", bounds.1),
                ("south", bounds.2),
                ("north", bounds.3),
            ] {
                extent.set_item(name, value)?;
            }
            row.set_item("bounds", extent)?;
            row.set_item("width", w.width)?;
            row.set_item("height", w.height)?;
            let bytes: Vec<_> = w.packed.iter().flat_map(|v| v.to_le_bytes()).collect();
            row.set_item("data_base64", STANDARD.encode(bytes))?;
            Some(row)
        } else {
            None
        };
        let (grid, unit, interval) = match &self.contour {
            Some((a, u, i)) => (Some(a.clone().into_pyarray(py)), *u, *i),
            None => (None, "kt", 5.),
        };
        let args = (
            key,
            bridge_format_iso_utc(selection.run.unix_timestamp())?,
            selection.hour,
            unit,
            interval,
            grid,
            bounds,
            wind,
            self.thickness.as_ref().map(|g| g.clone().into_pyarray(py)),
            self.thickness.as_ref().map(|_| 6.0),
        );
        Ok(Some(
            PyModule::import(py, "sharpmod_rs")?
                .call_method1("map_contour_frame", args)?
                .unbind(),
        ))
    }
}

// REPS components are relative to the axes of the rotated latitude/longitude
// grid. Project local east and north into those axes at each sampled point.
pub(super) fn earth_relative(lon: f64, lat: f64, u: f32, v: f32) -> (f32, f32) {
    let (sa, ca) = (90.0_f64 - 25.64728).to_radians().sin_cos();
    let (slon, clon) = (lon - 269.555534).to_radians().sin_cos();
    let (slat, clat) = lat.to_radians().sin_cos();
    let x = ca * clat + sa * slat * clon;
    let y = sa * slon;
    let norm = x.hypot(y);
    let (c, s) = ((x / norm) as f32, (y / norm) as f32);
    (c * u + s * v, -s * u + c * v)
}

fn barbs(selection: Selection, u: &Plane, v: &Plane) -> Result<Wind, Error> {
    let (ny, nx) = u.dim();
    let (width, height) = ((nx / 2).max(1), (ny / 2).max(1));
    let (w, e, s, n) = selection.model.domain().1;
    let cells = width * height;
    let mut east = Vec::with_capacity(cells);
    let mut north = Vec::with_capacity(cells);
    for y in 0..height {
        let lat = n - (y as f64 + 0.5) * (n - s) / height as f64;
        for x in 0..width {
            let i = (
                (2 * y + 1) * ny / (2 * height),
                (2 * x + 1) * nx / (2 * width),
            );
            let (a, b) = if selection.model == Model::Reps {
                let lon = w + (x as f64 + 0.5) * (e - w) / width as f64;
                earth_relative(lon, lat, u[i], v[i])
            } else {
                (u[i], v[i])
            };
            east.push(a);
            north.push(b);
        }
    }
    let packed = crate::wind_grid::pack(&east, &north, &vec![0; cells], &vec![true; cells], None)
        .map_err(Error::Invalid)?;
    Ok(Wind {
        width,
        height,
        packed,
    })
}

fn anomaly(s: Selection, heights: &Plane) -> Result<Plane, Error> {
    let climo = climate::evaluate_grid(s.run + time::Duration::hours(i64::from(s.hour)));
    let historic = projection::reproject(
        Grid::Global {
            width: climate::LON_COUNT,
            height: climate::LAT_COUNT,
            lon: -180.,
            lat: 90.,
            dx: 1.5,
            dy: -1.5,
        },
        &climo,
        projection::Sampling::Linear,
        (heights.ncols(), heights.nrows()),
        s.model.domain().1,
    )?;
    Ok((heights - historic) * 0.1)
}

fn dewpoints(t: &Plane, rh: &Plane) -> Plane {
    Zip::from(t).and(rh).map_collect(|&t, &rh| {
        bounded_dewpoint_from_rh(f64::from(t) - 273.15, f64::from(rh)) as f32 + 273.15
    })
}

pub(super) fn draw(
    s: Selection,
    p: Product,
    mut grids: HashMap<Variable, Plane>,
) -> Result<Frame, Error> {
    let level = p.inputs[0].pressure_level().unwrap_or(0);
    let aloft = matches!(p.inputs[0], U(1..));
    let wind = if aloft || p.with_wind() {
        Some(barbs(s, &grids[&U(level)], &grids[&V(level)])?)
    } else {
        None
    };
    if matches!(s.model, Model::Gefs | Model::Reps | Model::Pearp)
        && grids.contains_key(&Temperature)
        && grids.contains_key(&Humidity)
    {
        let td = dewpoints(&grids[&Temperature], &grids[&Humidity]);
        grids.insert(Dewpoint, td);
    }
    let values = match p.inputs {
        _ if s.model != Model::Pearp && p.accumulated_rate() => {
            let n = p.interval(s.model) as f32;
            let rate = |i: usize| &grids[&p.inputs[i]] / n;
            if p.key == "prate-ptype" {
                Zip::from(&grids[&p.inputs[0]])
                    .and(&grids[&p.inputs[1]])
                    .and(&grids[&p.inputs[2]])
                    .and(&grids[&p.inputs[3]])
                    .map_collect(|&r, &s, &f, &i| {
                        pearp::dominant_rate([r / n, s / n, f / n, i / n])
                    })
            } else {
                let mut result = rate(0);
                if p.inputs.len() == 2 {
                    result += &rate(1);
                }
                if matches!(p.key, "prate" | "prate-rain") {
                    result /= 25.4;
                }
                result
            }
        }
        [Precipitation | ThreeHourRain] if s.model != Model::Pearp => &grids[&p.inputs[0]] / 25.4,
        [LevelRh(_)] => grids[&p.inputs[0]].mapv(|x| x.clamp(0., 100.)),
        [Native(f)] => grids[&p.inputs[0]].mapv(|v| f.convert(v, s.hour)),
        [AirTemp(l), LevelQ(_)] => Zip::from(&grids[&AirTemp(*l)])
            .and(&grids[&LevelQ(*l)])
            .map_collect(|&t, &q| {
                if !t.is_finite() || !q.is_finite() {
                    return f32::NAN;
                }
                let td = dewpoint_from_specific_humidity(q.into(), (*l).into()) as f32 + 273.15;
                fahrenheit(td.min(t))
            }),
        [LevelQ(l), AirTemp(_)] => Zip::from(&grids[&AirTemp(*l)])
            .and(&grids[&LevelQ(*l)])
            .map_collect(|&t, &q| {
                relative_humidity_from_specific(q.into(), (*l).into(), f64::from(t) - 273.15) as f32
            }),
        [LevelQ(_)] => &grids[&p.inputs[0]] * 1000.,
        [AirTemp(l), LevelRh(_)] => {
            dewpoints(&grids[&AirTemp(*l)], &grids[&LevelRh(*l)]).mapv(fahrenheit)
        }
        [AirTemp(_)] => grids[&p.inputs[0]].mapv(fahrenheit),
        [Pressure] => &grids[&Pressure] * 0.01,
        _ => match p.key {
            "temp-spread" => &grids[&Temperature] * 1.8,
            "tmp-2m" | "tmp-2m-wind" => grids[&Temperature].mapv(fahrenheit),
            "dpt-2m" | "dpt-2m-wind" => grids[&Dewpoint].mapv(fahrenheit),
            "thetae-2m" => Zip::from(&grids[&Pressure])
                .and(&grids[&Temperature])
                .and(&grids[&Dewpoint])
                .map_collect(|&p, &t, &td| eval_theta_e(p, t, td)),
            "lapse-700-500" => Zip::from(&grids[&AirTemp(700)])
                .and(&grids[&AirTemp(500)])
                .and(&grids[&Height(700)])
                .and(&grids[&Height(500)])
                .map_collect(|&t0, &t1, &z0, &z1| eval_lapse(t0, t1, z0, z1)),
            "hgt-anom-500" => anomaly(s, &grids[&Height(500)])?,
            "mslp" => &grids[&Mslp] * 0.01,
            "gust" | "wind-10m" if p.inputs[0] != U(0) => &grids[&p.inputs[0]] * KNOTS,
            _ if s.model == Model::Pearp
                && matches!(
                    p.inputs[0],
                    Pe(_) | Precipitation | AirTemp(_) | LevelRh(_) | Pressure | Height(50)
                ) =>
            {
                pearp::values(p, s.hour, &grids)
            }
            "pwat" => &grids[&p.inputs[0]] / 25.4,
            "snod" => &grids[&SnowDepth] / 0.0254,
            "prate" => &grids[&PrecipRate] * (3600. / 25.4),
            "prate-snow" => &grids[&SnowRate] * 3600.,
            "mlcin" | "sbcin" => grids[&p.inputs[0]].mapv(|v| -v.abs()),
            _ if matches!(p.inputs[0], U(_)) => Zip::from(&grids[&U(level)])
                .and(&grids[&V(level)])
                .map_collect(|&u, &v| u.hypot(v) * KNOTS),
            _ => grids
                .remove(&p.inputs[0])
                .expect("loaded requested quantity"),
        },
    };
    let contour = if (aloft && grids.contains_key(&Height(level))) || p.key == "hgt-anom-500" {
        Some((
            &grids[&Height(level)] * 0.1,
            "dam",
            if level > 500 || !aloft { 3. } else { 6. },
        ))
    } else {
        grids
            .get(&Mslp)
            .map(|mslp| (mslp * 0.01, "hPa", if p.key == "mslp" { 4. } else { 2. }))
    };
    let thickness =
        (p.key == "prate-ptype").then(|| (&grids[&Height(500)] - &grids[&Height(1000)]) * 0.1);
    Ok(Frame {
        thickness,
        values,
        wind,
        contour,
    })
}

fn fahrenheit(k: f32) -> f32 {
    (k - 273.15) * 1.8 + 32.
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn winds_rotate_with_the_canadian_grid() {
        let (u, v) = earth_relative(-90.444466, 49., 5., 0.);
        assert!((u - 5.).abs() < 1e-5 && v.abs() < 1e-5);
        let (u, v) = earth_relative(-68., 45., 5., 0.);
        assert!(v < 0. && (u.hypot(v) - 5.).abs() < 1e-5);
    }
}
