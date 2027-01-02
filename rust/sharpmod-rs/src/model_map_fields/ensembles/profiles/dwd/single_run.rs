//! Request a named deterministic model from the Single Runs API. The
//! standard access layer owns credentials, retries and endpoint selection.
use super::*;
use pyo3::exceptions::PyValueError;

pub(super) const LEVELS: &[u16] = &[
    1000, 925, 850, 700, 600, 500, 400, 300, 250, 200, 150, 100, 50,
];

pub(super) fn failure(err: PyErr) -> Error {
    Error::Invalid(format!(
        "ICON supplement unavailable: {}",
        crate::openmeteo_logic::redact_core(&err.to_string())
    ))
}

pub(super) fn read(
    py: Python<'_>,
    access: &Bound<'_, PyAny>,
    s: Selection,
    cell: Cell,
) -> PyResult<Column> {
    let query = PyDict::new(py);
    query.set_item(
        "models",
        if s.model == Icon {
            "icon_global"
        } else {
            "icon_eu"
        },
    )?;
    query.set_item("latitude", cell.latitude)?;
    query.set_item("longitude", cell.longitude)?;
    query.set_item("cell_selection", "nearest")?;
    query.set_item("elevation", "nan")?;
    query.set_item("run", format!("{}T{:02}:00", s.run.date(), s.run.hour()))?;
    query.set_item("timeformat", "unixtime")?;
    query.set_item("timezone", "UTC")?;
    query.set_item("forecast_hours", s.hour + 1)?;
    query.set_item("temperature_unit", "celsius")?;
    query.set_item("wind_speed_unit", "ms")?;
    let mut fields = Vec::new();
    if s.model == IconEu {
        fields.push("relative_humidity_2m".to_owned());
    }
    let native = s.member_fields();
    for &p in LEVELS {
        for (var, field) in [
            (LevelRh(p), "relative_humidity"),
            (Height(p), "geopotential_height"),
            (AirTemp(p), "temperature"),
            (U(p), "wind_speed"),
            (V(p), "wind_direction"),
        ] {
            if !native.contains(&var) {
                fields.push(format!("{field}_{p}hPa"));
            }
        }
    }
    query.set_item("hourly", fields.join(","))?;
    let module = PyModule::import(py, "sharpmod.providers.openmeteo_access")?;
    let answer = module.call_method1("fetch_json", (access, query))?;
    decode(&answer, s, cell, &native)
}

fn decode(
    answer: &Bound<'_, PyAny>,
    s: Selection,
    cell: Cell,
    native: &[Variable],
) -> PyResult<Column> {
    let latitude = answer.get_item("latitude")?.extract::<f64>()?;
    let longitude = answer.get_item("longitude")?.extract::<f64>()?;
    let distance = crate::era5_math::haversine_distance_km(
        cell.latitude,
        cell.longitude,
        cell.latitude.to_radians().cos(),
        latitude,
        longitude,
    );
    let radius = if s.model == Icon { 20. } else { 10. };
    if !(-90.0..=90.).contains(&latitude)
        || !(-180.0..=180.).contains(&longitude)
        || !(0.0..=radius).contains(&distance)
    {
        return Err(PyValueError::new_err(
            "ICON grid point too far from the member",
        ));
    }
    let units = answer.get_item("hourly_units")?;
    let data = answer.get_item("hourly")?;
    let times = data.get_item("time")?;
    let t = s.run.unix_timestamp();
    if units.get_item("time")?.extract::<String>()? != "unixtime"
        || times.get_item(0)?.extract::<i64>()? != t
        || times.get_item(s.hour)?.extract::<i64>()? != t + i64::from(s.hour) * 3600
    {
        return Err(PyValueError::new_err(
            "ICON cycle or valid time differs from the member",
        ));
    }
    let read = |name: &str, unit: &str| -> PyResult<f64> {
        if units.get_item(name)?.extract::<String>()? != unit {
            return Err(PyValueError::new_err(format!(
                "Unexpected ICON units for {name}"
            )));
        }
        let value = data
            .get_item(name)?
            .get_item(s.hour)?
            .extract::<Option<f64>>()?;
        value
            .filter(|v| v.is_finite())
            .ok_or_else(|| PyValueError::new_err(format!("Missing ICON {name}")))
    };
    let mut values = Values::new();
    if s.model == IconEu {
        values.insert(Humidity, read("relative_humidity_2m", "%")?);
    }
    for &p in LEVELS {
        let at = |field: &str, unit| read(&format!("{field}_{p}hPa"), unit);
        values.insert(LevelRh(p), at("relative_humidity", "%")?);
        if !native.contains(&Height(p)) {
            values.insert(Height(p), at("geopotential_height", "m")?);
        }
        if !native.contains(&AirTemp(p)) {
            values.insert(AirTemp(p), at("temperature", "°C")? + 273.15);
            let speed = at("wind_speed", "m/s")?;
            let direction = at("wind_direction", "°")?;
            if !(0.0..=360.).contains(&direction) || !(0.0..=240.).contains(&speed) {
                return Err(PyValueError::new_err(format!(
                    "Invalid ICON wind at {p} hPa"
                )));
            }
            let (sin, cos) = direction.to_radians().sin_cos();
            values.insert(U(p), -speed * sin);
            values.insert(V(p), -speed * cos);
        }
    }
    for (&var, &v) in &values {
        if !var.valid(v as f32) {
            return Err(PyValueError::new_err(format!("Invalid ICON {var:?}")));
        }
    }
    Ok(Column {
        provider: "Open-Meteo Single Runs",
        cell,
        values,
        latitude,
        longitude,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_time_grid_units_and_winds_before_combining_fields() {
        Python::initialize();
        Python::attach(|py| {
            let s = Selection {
                model: IconEu,
                run: OffsetDateTime::UNIX_EPOCH,
                hour: 1,
            };
            let cell = Cell {
                latitude: 50.,
                longitude: 8.,
                grid: Grid::Mesh,
                index: 0,
            };
            let result = PyDict::new(py);
            let units = PyDict::new(py);
            let data = PyDict::new(py);
            result.set_item("latitude", 50.01).unwrap();
            result.set_item("longitude", 7.99).unwrap();
            result.set_item("hourly_units", &units).unwrap();
            result.set_item("hourly", &data).unwrap();
            units.set_item("time", "unixtime").unwrap();
            data.set_item("time", [0, 3600]).unwrap();
            units.set_item("relative_humidity_2m", "%").unwrap();
            data.set_item("relative_humidity_2m", [61., 73.]).unwrap();
            let native = s.member_fields();
            for &p in LEVELS {
                for (name, unit, value) in [
                    ("relative_humidity", "%", 50.),
                    ("geopotential_height", "m", 7000.),
                    ("temperature", "°C", -15.),
                    ("wind_speed", "m/s", 12.),
                    ("wind_direction", "°", 270.),
                ] {
                    if native.contains(&AirTemp(p)) && name != "relative_humidity" {
                        continue;
                    }
                    let key = format!("{name}_{p}hPa");
                    units.set_item(&key, unit).unwrap();
                    data.set_item(&key, [0., value]).unwrap();
                }
            }
            let check = || decode(result.as_any(), s, cell, &native);
            let col = check().unwrap();
            assert_eq!(col.values[&Humidity], 73.);
            assert_eq!(col.values[&AirTemp(700)], 258.15);
            assert!((col.values[&U(700)] - 12.).abs() < 1e-7 && col.values[&V(700)].abs() < 1e-7);
            assert!(!col.values.contains_key(&AirTemp(500)));
            assert_eq!(col.values[&LevelRh(500)], 50.);
            for times in [[-3600, 3600], [0, 7200]] {
                data.set_item("time", times).unwrap();
                assert!(check().is_err());
            }
            data.set_item("time", [0, 3600]).unwrap();
            result.set_item("latitude", 60.).unwrap();
            assert!(check().is_err());
            result.set_item("latitude", 50.).unwrap();
            units.set_item("wind_speed_700hPa", "km/h").unwrap();
            assert!(check().is_err());
            units.set_item("wind_speed_700hPa", "m/s").unwrap();
            data.set_item("relative_humidity_500hPa", [Some(50.), None])
                .unwrap();
            assert!(check().is_err());
        });
    }
}
