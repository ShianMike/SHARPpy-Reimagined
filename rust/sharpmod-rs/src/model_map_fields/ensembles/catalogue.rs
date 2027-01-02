use super::*;
use crate::bridge_protocol_rules::bridge_format_iso_utc;
use pyo3::{
    exceptions::PyValueError,
    types::{PyDict, PyList, PyTuple},
};
use time::UtcOffset;

impl Model {
    pub(super) fn first_member(self) -> u8 {
        match self {
            Icon | IconEu | IconD2 | Mogreps | MogrepsUk | Naefs => 1,
            _ => 0,
        }
    }

    pub(crate) fn member_range(self) -> std::ops::Range<u8> {
        let start = self.first_member();
        start..start + self.members() as u8
    }

    fn notes(self) -> String {
        match self {
            Pearp => "Météo-France GLOB025. The mean and spread include the control and 34 perturbed members.".into(),
            Gefs => "NOAA GEFS. Means use 30 perturbed members and exclude control. Supplementary means are calculated from the member files.".into(),
            Hgefs => "NOAA publishes the 62-member HGEFS mean and spread. Individual forecasts come from the matching GEFS or AIGEFS run.".into(),
            Naefs => "Bias-corrected GEFS and Canadian GEPS forecasts from NOAA. Member selection follows each file’s fields.".into(),
            MogrepsUk => "Three members per hourly run, on the Met Office 2 km output grid. Runs are not pooled.".into(),
            _ => format!("{} members from {}.",self.members(),self.provider()),
        }
    }

    fn spacing(self) -> f64 {
        match self {
            Aigefs | Hgefs | Pearp => 27.8,
            Icon => 20.,
            IconEu => 10.,
            IconD2 => 2.2,
            Mogreps => 20.,
            MogrepsUk => 2.2,
            Reps => 10.,
            Gefs | Naefs => 55.6,
        }
    }

    fn limits(self) -> [u32; 24] {
        std::array::from_fn(|i| self.limit(i as u8))
    }

    pub(crate) fn catalogue(self, py: Python<'_>) -> PyResult<Vec<Py<PyAny>>> {
        let api = PyModule::import(py, "sharpmod.providers.hrrr_products")?;
        let templates = PyDict::new(py);
        for model in ["hrrr", "gfs"] {
            for item in api
                .call_method1("available_products", (model,))?
                .try_iter()?
            {
                let item = item?;
                templates.set_item(item.getattr("key")?, item)?;
            }
        }
        let replace = PyModule::import(py, "dataclasses")?.getattr("replace")?;
        let mut result = Vec::new();
        let note = self.notes();
        for product in self.products() {
            let key = product.key;
            let style_key = if self == Pearp {
                pearp::style::template(product)
            } else {
                native::template(product)
            };
            let template = match style_key {
                "temp-spread" => templates.get_item("tmp-2m")?.unwrap(),
                "qpf-6h" | "qpf-1h" | "qpf-3h" => templates.get_item("apcp")?.unwrap(),
                key if key.starts_with("hgt-wind-") && !templates.contains(key)? => api
                    .call_method1(
                        "_height_wind_product",
                        (product.inputs[0].pressure_level().unwrap(),),
                    )?,
                _ => templates.get_item(style_key)?.ok_or_else(|| {
                    PyValueError::new_err(format!("Missing ensemble palette for {key}"))
                })?,
            };
            let attrs = PyDict::new(py);
            attrs.set_item("key", key)?;
            // Extra PEARP levels use the adjacent GFS wind band, while
            // retaining their own level name, barbs and contour interval.
            if self == Pearp
                && matches!(
                    key,
                    "hgt-wind-400" | "hgt-wind-800" | "hgt-wind-925" | "hgt-wind-1000"
                )
            {
                let band = if key == "hgt-wind-400" {
                    "hgt-wind-500"
                } else {
                    "hgt-wind-850"
                };
                attrs.set_item(
                    "palette",
                    templates.get_item(band)?.unwrap().getattr("palette")?,
                )?;
            }
            attrs.set_item("max_hours", product.first_hour(self))?;
            attrs.set_item("caveat", &note)?;
            attrs.set_item("thickness_interval", py.None())?;
            if !self.has_mslp() && product.with_wind() {
                attrs.set_item("contour", py.None())?;
            }
            if self.met_office() {
                for name in ["label", "chip", "description"] {
                    let text = template.getattr(name)?.extract::<String>()?;
                    attrs.set_item(name, text.replace("2 m", "1.5 m").replace("2m ", "1.5m "))?;
                }
            }
            if key == "temp-spread" {
                let height = if self.met_office() { "1.5 m" } else { "2 m" };
                attrs.set_item("label", format!("{height} Temperature Spread"))?;
                attrs.set_item("chip", format!("{height} Spread"))?;
                attrs.set_item(
                    "description",
                    if self.published_stats() {
                        "Temperature spread published by NOAA."
                    } else {
                        "Population standard deviation of member temperatures."
                    },
                )?;
                let options = PyDict::new(py);
                options.set_item("ticks", (0., 2., 4., 6., 10., 16., 24.))?;
                options.set_item("display", "temperature-difference")?;
                let stops = PyTuple::new(
                    py,
                    [
                        (0., "#eff7fa"),
                        (1., "#b9dded"),
                        (2., "#78bdd5"),
                        (4., "#347fbb"),
                        (6., "#3f499d"),
                        (8., "#7855a4"),
                        (10., "#ca6488"),
                        (12., "#ed7055"),
                        (16., "#ffaa49"),
                        (24., "#ffed91"),
                    ],
                )?;
                attrs.set_item(
                    "palette",
                    api.getattr("Palette")?
                        .call((stops, "°F"), Some(&options))?,
                )?;
            } else if product.distribution() {
                attrs.set_item(
                    "caveat",
                    "ECCC REPS statistic from 20 perturbed members. Control is excluded.",
                )?;
            } else if !self.member_range().is_empty() {
                let aggregate = if self == Naefs
                    && (matches!(product.inputs[0], parameters::Variable::Omega(_))
                        || matches!(product.inputs[0],parameters::Variable::Native(q) if q.naefs_gefs_only()))
                {
                    attrs.set_item(
                        "caveat",
                        "Bias-corrected NAEFS GEFS members 01–30 only. The mean excludes GEPS.",
                    )?;
                    "GEFS mean"
                } else if matches!(
                    product.inputs[0],
                    parameters::Variable::Pe(parameters::PearpField::PhaseType(_))
                ) {
                    "Most likely"
                } else {
                    "Mean"
                };
                let variants = std::iter::once((key.to_owned(), aggregate.to_owned())).chain(
                    self.member_range()
                        .filter(|&id| product.permits(self, id))
                        .map(|id| {
                            let label = if self == Naefs {
                                if id <= 30 {
                                    format!("GEFS {id:02}")
                                } else {
                                    format!("GEPS {:02}", id - 30)
                                }
                            } else if self == Hgefs {
                                if id <= 30 {
                                    format!("GEFS {id:02}")
                                } else {
                                    format!("AIGEFS {:02}", id - 31)
                                }
                            } else if id == 0 && matches!(self, Gefs | Aigefs | Pearp | Reps) {
                                "Control".into()
                            } else if self.met_office() {
                                format!("Run member {id}")
                            } else {
                                format!("Member {id:02}")
                            };
                            (format!("{key}-member-{id:02}"), label)
                        }),
                );
                attrs.set_item("variants", PyTuple::new(py, variants.collect::<Vec<_>>())?)?;
            }
            match key {
                "qpf-48h" | "qpf-24h" | "qpf-12h" | "qpf-6h" | "qpf-3h" | "qpf-1h" => {
                    let n = product.window();
                    let unit = if n == 1 { "hour" } else { "hours" };
                    attrs.set_item("label", format!("{n}-hour Precipitation"))?;
                    attrs.set_item("chip", format!("{n} h QPF"))?;
                    attrs.set_item(
                        "description",
                        format!("Liquid-equivalent precipitation over the preceding {n} {unit}."),
                    )?;
                }
                "mlcape" | "mlcin" => {
                    let parcel = if self.met_office() {
                        "lowest 500 m"
                    } else {
                        "provider mixed layer"
                    };
                    let diagnostic = if key == "mlcape" {
                        "Convective available potential energy"
                    } else {
                        "Convective inhibition"
                    };
                    attrs.set_item("description", format!("{diagnostic} for the {parcel}."))?;
                }
                "mucape" if self == Gefs => attrs.set_item(
                    "description",
                    "CAPE of the most unstable parcel in the lowest 180 hPa.",
                )?,
                "mucape" => attrs.set_item(
                    "description",
                    "CAPE of the most unstable parcel below 500 hPa.",
                )?,
                "prate-snow" => {
                    attrs.set_item("description", "Liquid-equivalent snowfall rate.")?
                }
                "wind-10m" if !matches!(product.inputs[0], parameters::Variable::Speed) => {
                    attrs.set_item("description", "Speed of the 10 m wind vector. The mean uses the ensemble-mean wind components.")?;
                }
                "tmp-2m-wind" | "dpt-2m-wind" | "thetae-2m" if !self.has_mslp() => {
                    attrs.set_item(
                        "description",
                        "Surface field with 10 m wind barbs in knots.",
                    )?;
                }
                _ => {}
            }
            if self == Pearp {
                pearp::style::configure(&api, &attrs, product)?;
            } else {
                native::configure(self, &api, &attrs, product)?;
                // The GEFS streams encode these planes directly, with the
                // same display units as their GFS counterparts.
                if self == Gefs && matches!(key, "gust" | "prate" | "sbcin") {
                    attrs.set_item(
                        "palette",
                        templates.get_item(key)?.unwrap().getattr("palette")?,
                    )?;
                }
            }
            result.push(replace.call((&template,), Some(&attrs))?.unbind());
        }
        Ok(result)
    }
}

fn lookup(key: &str) -> PyResult<Model> {
    model(key).ok_or_else(|| PyValueError::new_err("Unknown ensemble model"))
}

#[pyfunction]
fn ensemble_bounds(key: &str) -> PyResult<Bounds> {
    Ok(lookup(key)?.domain().1)
}

#[pyfunction]
fn ensemble_cycle_limits(key: &str) -> PyResult<Vec<u32>> {
    Ok(lookup(key)?.limits().to_vec())
}

#[pyfunction]
fn ensemble_forecast_hours(key: &str, cycle: u8) -> PyResult<Vec<u32>> {
    Ok(lookup(key)?.hours(cycle))
}

#[pyfunction]
fn ensemble_product_hours<'py>(
    py: Python<'py>,
    key: &str,
    cycle: u8,
) -> PyResult<Bound<'py, PyDict>> {
    let m = lookup(key)?;
    let map = PyDict::new(py);
    let hours = m.hours(cycle);
    for p in m.products() {
        let leads: Vec<_> = hours
            .iter()
            .copied()
            .filter(|&h| p.available_at(m, cycle, h))
            .collect();
        if leads.len() != hours.len() {
            map.set_item(p.key, leads)?;
        }
    }
    Ok(map)
}

#[pyfunction]
fn ensemble_request<'py>(
    py: Python<'py>,
    model: &str,
    product: &Bound<'py, PyAny>,
    key: &str,
    cycle: u8,
    hour: u32,
    require_interval: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let m = lookup(model)?;
    let (p, _) = parameters::Product::lookup(m, key)
        .map_err(|_| PyValueError::new_err("Invalid ensemble product"))?;
    // Saved-frame lookups resolve product keys at hour zero before testing
    // their list of leads. NAEFS starts at F003 and accumulations start later.
    if !p.valid_request(m, cycle, hour, require_interval) {
        return Ok(py.None().into_bound(py));
    }
    if key == p.key {
        return Ok(product.clone());
    }
    let attrs = PyDict::new(py);
    attrs.set_item("key", key)?;
    PyModule::import(py, "dataclasses")?.call_method("replace", (product,), Some(&attrs))
}

#[pyfunction]
fn ensemble_forecast_models(
    py: Python<'_>,
    now: OffsetDateTime,
    count: usize,
) -> PyResult<Vec<Py<PyDict>>> {
    let now = now.to_offset(UtcOffset::UTC);
    let whole_hour = now.replace_time(time::Time::from_hms(now.hour(), 0, 0).unwrap());
    // GEFS already has a catalog entry with native member IDs for the CLI
    // and ensemble analysis. Add its maps without duplicating that row.
    ALL.into_iter()
        .filter(|&m| m != Gefs)
        .map(|m| {
            let cycle = whole_hour - time::Duration::hours(i64::from(now.hour() % m.interval()));
            let interval = time::Duration::hours(i64::from(m.interval()));
            let suggested = m.suggested_run(now);
            let runs = (0..count.clamp(1, 96))
                .map(|n| bridge_format_iso_utc((cycle - interval * (n as i32)).unix_timestamp()))
                .collect::<PyResult<Vec<_>>>()?;
            let (domain, (w, e, s, n)) = m.domain();
            let bounds = PyDict::new(py);
            for (k, v) in [("west", w), ("east", e), ("south", s), ("north", n)] {
                bounds.set_item(k, v)?;
            }
            let row = PyDict::new(py);
            row.set_item("key", m.key())?;
            row.set_item("label", m.label())?;
            row.set_item("soundings_available", true)?;
            row.set_item("domain", domain)?;
            row.set_item("bounds", bounds)?;
            row.set_item("outline", PyList::empty(py))?;
            row.set_item(
                "cycles",
                PyList::new(py, (0..24u8).step_by(usize::from(m.interval())))?,
            )?;
            row.set_item("forecast_hours", m.hours(0))?;
            row.set_item("max_forecast_hours", m.limits().to_vec())?;
            row.set_item("default_forecast_hour", 6)?;
            row.set_item("grid_spacing_km", m.spacing())?;
            let mut notes = m.notes();
            notes.push_str(match m {
                    Pearp => " Maps and member soundings are public. Soundings extend to 200 hPa.",
                    Reps => " Soundings include the mean, control and 20 perturbed members.",
                    Aigefs => " Combined soundings use AIGEFS aloft and the same GEFS member number or mean at the surface. After F240, both use shared 0.5° points.",
                    Hgefs => " Combined soundings use the HGEFS mean aloft and the GEFS mean at the surface.",
                    Icon => " Combined soundings use the selected member at the surface and deterministic ICON aloft via Open-Meteo or DWD.",
                    IconEu => " Combined soundings use the selected member where published. Deterministic ICON-EU via Open-Meteo or DWD supplies humidity and the remaining upper-air fields.",
                    Naefs => " Soundings use the raw 30 GEFS and 20 GEPS members or their weighted mean. Maps use bias-corrected forecasts.",
                    IconD2 => " Member profiles extend to 500 hPa.",
                    MogrepsUk => " Member profiles start at F001.",
                    _ => " Choose a member from the selected run for a sounding.",
                });
            row.set_item("notes", notes)?;
            let members: Vec<_> = m
                .sounding_members()
                .map(|n| format!("{n:02}"))
                .collect();
            row.set_item("members", members)?;
            row.set_item(
                "suggested_run",
                bridge_format_iso_utc(suggested.unix_timestamp())?,
            )?;
            row.set_item("recent_runs", runs)?;
            Ok(row.unbind())
        })
        .collect()
}

#[pyfunction]
fn ensemble_model_status(
    py: Python<'_>,
    key: &str,
    run: OffsetDateTime,
    hour: u32,
    now: OffsetDateTime,
) -> PyResult<Py<PyDict>> {
    let m = lookup(key)?;
    let selection = Selection::new(key, run, hour)
        .ok_or_else(|| PyValueError::new_err("Invalid ensemble run or hour"))?;
    let runtime = crate::weather::runtime()?;
    let (state, message) = py.detach(|| runtime.block_on(download::status(selection)));
    let row = PyDict::new(py);
    row.set_item("model", key)?;
    row.set_item("provider", m.provider())?;
    row.set_item("run_time", bridge_format_iso_utc(run.unix_timestamp())?)?;
    row.set_item("forecast_hour", hour)?;
    row.set_item("state", state)?;
    row.set_item("message", message)?;
    row.set_item("checked_at", bridge_format_iso_utc(now.unix_timestamp())?)?;
    Ok(row.unbind())
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ensemble_product_hours, module)?)?;
    module.add_function(wrap_pyfunction!(ensemble_request, module)?)?;
    module.add_function(wrap_pyfunction!(ensemble_bounds, module)?)?;
    module.add_function(wrap_pyfunction!(ensemble_cycle_limits, module)?)?;
    module.add_function(wrap_pyfunction!(ensemble_forecast_hours, module)?)?;
    module.add_function(wrap_pyfunction!(ensemble_forecast_models, module)?)?;
    module.add_function(wrap_pyfunction!(ensemble_model_status, module)?)?;
    Ok(())
}
