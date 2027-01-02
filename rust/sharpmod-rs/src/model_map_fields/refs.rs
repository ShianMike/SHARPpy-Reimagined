//! NOAA/NCEP operational REFS ensemble-mean maps.

use pyo3::{
    prelude::*,
    types::{PyDateAccess, PyDateTime, PyDict, PyTimeAccess, PyTuple},
};

use crate::map_products::{derive_refs_member_ehi_0_1km, derive_refs_member_ehi_0_3km, ptype};

struct SpcCapeSpec<'a> {
    key: &'a str,
    label: &'a str,
    chip: &'a str,
    field_name: &'a str,
    level: &'a str,
    variants: Option<&'a [(&'a str, &'a str)]>,
    description: &'a str,
}

const SBCAPE_VARIANTS: &[(&str, &str)] = &[
    ("sbcape-min", "Ensemble Minimum"),
    ("sbcape", "Ensemble Mean"),
    ("sbcape-max", "Ensemble Maximum"),
];

fn spc_cape_product(
    py: Python<'_>,
    catalogue: &Bound<'_, PyModule>,
    spec: &SpcCapeSpec<'_>,
) -> PyResult<Py<PyAny>> {
    let field_spec = catalogue.getattr("FieldSpec")?;
    let fields = (
        field_spec.call1((spec.field_name, "sfc", "CAPE", spec.level))?,
        field_spec.call1(("ushr06", "sfc", "UGRD", "0-6000 m above ground"))?,
        field_spec.call1(("vshr06", "sfc", "VGRD", "0-6000 m above ground"))?,
    );
    let options = PyDict::new(py);
    options.set_item("key", spec.key)?;
    options.set_item("label", spec.label)?;
    options.set_item("chip", spec.chip)?;
    options.set_item("category", "Instability")?;
    options.set_item("fields", fields)?;
    options.set_item(
        "derive",
        catalogue.getattr("_single")?.call1((spec.field_name,))?,
    )?;
    options.set_item("palette", catalogue.getattr("PALETTE_CAPE")?)?;
    options.set_item("wind", true)?;
    if let Some(variants) = spec.variants {
        options.set_item("variants", PyTuple::new(py, variants.iter().copied())?)?;
    }
    options.set_item("description", spec.description)?;
    options.set_item(
        "caveat",
        "Uses SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) when published; can publish after other REFS fields.",
    )?;
    Ok(catalogue
        .getattr("HrrrProduct")?
        .call((), Some(&options))?
        .unbind())
}

struct SpcWindowSpec<'a> {
    key: &'a str,
    label: &'a str,
    chip: &'a str,
    category: &'a str,
    field_name: &'a str,
    variable: &'a str,
    level: &'a str,
    palette_attr: &'a str,
    max_hours: u16,
    description: &'a str,
    caveat: &'a str,
}

fn spc_window_product(
    py: Python<'_>,
    catalogue: &Bound<'_, PyModule>,
    spec: &SpcWindowSpec<'_>,
) -> PyResult<Py<PyAny>> {
    let field = catalogue.getattr("FieldSpec")?.call1((
        spec.field_name,
        "sfc",
        spec.variable,
        spec.level,
    ))?;
    let options = PyDict::new(py);
    options.set_item("key", spec.key)?;
    options.set_item("label", spec.label)?;
    options.set_item("chip", spec.chip)?;
    options.set_item("category", spec.category)?;
    options.set_item("fields", (field,))?;
    options.set_item(
        "derive",
        catalogue.getattr("_single")?.call1((spec.field_name,))?,
    )?;
    options.set_item("palette", catalogue.getattr(spec.palette_attr)?)?;
    options.set_item("max_hours", spec.max_hours)?;
    options.set_item("description", spec.description)?;
    options.set_item("caveat", spec.caveat)?;
    Ok(catalogue
        .getattr("HrrrProduct")?
        .call((), Some(&options))?
        .unbind())
}

const SURFACE_WIND_WINDOW_SPECS: [SpcWindowSpec<'static>; 2] = [
    SpcWindowSpec {
        key: "wind-10m-4h",
        label: "10-m Wind Speed (4-h Max)",
        chip: "10 m Wind 4h",
        category: "Surface",
        field_name: "wspd10m4h",
        variable: "WIND",
        level: "10 m above ground",
        palette_attr: "PALETTE_SURFACE_WIND",
        max_hours: 4,
        description: "Ensemble-maximum 10 m AGL wind speed over the 4 hours ending at the selected forecast time.",
        caveat: "Computed where reflectivity exceeds 20 dBZ in SPC's 11-member REFS ensemble; available from F004 through F060.",
    },
    SpcWindowSpec {
        key: "wind-10m-24h",
        label: "10-m Wind Speed (24-h Max)",
        chip: "10 m Wind 24h",
        category: "Surface",
        field_name: "wspd10m24h",
        variable: "WIND",
        level: "10 m above ground",
        palette_attr: "PALETTE_SURFACE_WIND",
        max_hours: 24,
        description: "Ensemble-maximum 10 m AGL wind speed over the 24 hours ending at the selected forecast time.",
        caveat: "Computed where reflectivity exceeds 20 dBZ in SPC's 11-member REFS ensemble for 24-hour windows spaced every 12 hours.",
    },
];

const RADAR_WINDOW_SPECS: [SpcWindowSpec<'static>; 2] = [
    SpcWindowSpec {
        key: "refc-4h",
        label: "Reflectivity (4-h Max)",
        chip: "4-h Max Refl",
        category: "Radar",
        field_name: "refc4h",
        variable: "REFD",
        level: "1000 m above ground",
        palette_attr: "PALETTE_REFLECTIVITY",
        max_hours: 4,
        description: "Ensemble-maximum 1 km AGL simulated reflectivity over the 4 hours ending at the selected forecast time, in dBZ.",
        caveat: "Uses SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) from F004 through F060; can publish after other REFS fields.",
    },
    SpcWindowSpec {
        key: "refc-24h",
        label: "Reflectivity (24-h Max)",
        chip: "24-h Max Refl",
        category: "Radar",
        field_name: "refc24h",
        variable: "REFD",
        level: "1000 m above ground",
        palette_attr: "PALETTE_REFLECTIVITY",
        max_hours: 24,
        description: "Ensemble-maximum 1 km AGL simulated reflectivity over the 24 hours ending at the selected forecast time, in dBZ.",
        caveat: "Uses SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) for 24-hour windows spaced every 12 hours; can publish after other REFS fields.",
    },
];

const PRECIPITATION_WINDOW_SPECS: [SpcWindowSpec<'static>; 4] = [
    SpcWindowSpec {
        key: "qpf-3h",
        label: "3-h QPF Mean",
        chip: "3-h QPF",
        category: "Precipitation",
        field_name: "qpf3h",
        variable: "APCP",
        level: "surface",
        palette_attr: "PALETTE_PRECIPITATION",
        max_hours: 3,
        description: "Ensemble-mean 3-hour quantitative precipitation forecast (QPF) over the 3 hours ending at the selected forecast time, in inches.",
        caveat: "Uses SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) at 3-hour steps from F003 through F060; can publish after other REFS fields.",
    },
    SpcWindowSpec {
        key: "qpf-6h",
        label: "6-h QPF Mean",
        chip: "6-h QPF",
        category: "Precipitation",
        field_name: "qpf6h",
        variable: "APCP",
        level: "surface",
        palette_attr: "PALETTE_PRECIPITATION",
        max_hours: 6,
        description: "Ensemble-mean 6-hour quantitative precipitation forecast (QPF) over the 6 hours ending at the selected forecast time, in inches.",
        caveat: "Uses SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) at 6-hour steps from F006 through F060; can publish after other REFS fields.",
    },
    SpcWindowSpec {
        key: "qpf-24h",
        label: "24-h QPF Mean",
        chip: "24-h QPF",
        category: "Precipitation",
        field_name: "qpf24h",
        variable: "APCP",
        level: "surface",
        palette_attr: "PALETTE_PRECIPITATION",
        max_hours: 24,
        description: "Ensemble-mean 24-hour quantitative precipitation forecast (QPF) over the 24 hours ending at the selected forecast time, in inches.",
        caveat: "Uses SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) for 24-hour windows spaced every 12 hours; can publish after other REFS fields.",
    },
    SpcWindowSpec {
        key: "qpf-48h",
        label: "48-h QPF Mean",
        chip: "48-h QPF",
        category: "Precipitation",
        field_name: "qpf48h",
        variable: "APCP",
        level: "surface",
        palette_attr: "PALETTE_PRECIPITATION",
        max_hours: 48,
        description: "Ensemble-mean 48-hour quantitative precipitation forecast (QPF) over the 48 hours ending at the selected forecast time, in inches.",
        caveat: "Uses SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) for 48-hour windows spaced every 12 hours; can publish after other REFS fields.",
    },
];

/// The 1-h QPF / consensus P-Type composite with mean isobars and thickness.
///
/// The Zarr decode publishes `pmsl_mean` already converted to hectopascals,
/// so the isobar contour needs no converter. The thickness comes alongside it
/// in the same decoded frame.
fn qpf_ptype_product(py: Python<'_>, catalogue: &Bound<'_, PyModule>) -> PyResult<Py<PyAny>> {
    let field = catalogue
        .getattr("FieldSpec")?
        .call1(("qpf1h_ptype", "sfc", "APCP", "surface"))?;
    let contour_options = PyDict::new(py);
    contour_options.set_item("label", "hPa")?;
    let options = PyDict::new(py);
    options.set_item("key", "qpf-1h-ptype")?;
    options.set_item(
        "label",
        "1-h QPF, Precipitation Type, 1000-500 mb Thickness",
    )?;
    options.set_item("chip", "1h QPF / P-Type + Thick")?;
    options.set_item("category", "Precipitation")?;
    options.set_item("fields", (field,))?;
    options.set_item(
        "derive",
        catalogue.getattr("_single")?.call1(("qpf1h_ptype",))?,
    )?;
    options.set_item(
        "palette",
        ptype::rate_palette(catalogue, "in", ptype::PTYPE_LABELS)?,
    )?;
    options.set_item("max_hours", 1u16)?;
    options.set_item(
        "contour",
        catalogue
            .getattr("ContourSpec")?
            .call(("mslp", 2.0), Some(&contour_options))?,
    )?;
    options.set_item("thickness_interval", 6.0)?;
    options.set_item("description", "Ensemble-mean 1-hour quantitative precipitation forecast (QPF) in inches, shaded by the consensus dominant precipitation type (rain, snow, freezing rain, or sleet), with 2 hPa ensemble-mean sea-level-pressure isobars and 1000-500 mb thickness lines.")?;
    options.set_item("caveat", "Uses SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) from F001 through F060; only cells with at least 0.01 in of 1-hour QPF are shaded. The REFS mean omits 1000 mb height, so the thickness uses z500_mean over a hydrostatic 1000 mb height derived from pmsl_mean and t2m_mean.")?;
    Ok(catalogue
        .getattr("HrrrProduct")?
        .call((), Some(&options))?
        .unbind())
}

const WINTER_WINDOW_SPECS: [SpcWindowSpec<'static>; 1] = [SpcWindowSpec {
    key: "snow-1h",
    label: "1-h Snowfall",
    chip: "1-h Snow",
    category: "Winter Weather",
    field_name: "snow1h",
    variable: "ASNOW",
    level: "surface",
    palette_attr: "PALETTE_SNOW_DEPTH",
    max_hours: 1,
    description: "Ensemble-mean 1-hour snowfall accumulation over the hour ending at the selected forecast time, in inches.",
    caveat: "Uses SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) from F001 through F060; can publish after other REFS fields.",
}];

pub(crate) fn catalogue(py: Python<'_>) -> PyResult<Vec<Py<PyAny>>> {
    let catalogue = PyModule::import(py, "sharpmod.providers.hrrr_products")?;
    let shared = catalogue.getattr("PRODUCTS")?;
    let mut products = ["hgt-wind-500", "hgt-wind-700", "hgt-wind-850"]
        .into_iter()
        .map(|key| shared.get_item(key).map(Bound::unbind))
        .collect::<PyResult<Vec<_>>>()?;

    let replace = PyModule::import(py, "dataclasses")?.getattr("replace")?;
    let pressure =
        catalogue
            .getattr("FieldSpec")?
            .call1(("mslp", "sfc", "MSLET", "mean sea level"))?;
    let isobars = ptype::sea_level_contour(&catalogue, 2.0)?;
    let u = catalogue.getattr("F_U10")?;
    let v = catalogue.getattr("F_V10")?;
    for (key, field, label) in [
        ("tmp-2m", "F_TMP2M", "2-m Temperature, MSLP, Wind"),
        ("dpt-2m", "F_DPT2M", "2-m Dewpoint, MSLP, Wind"),
    ] {
        let template = shared.get_item(key)?;
        let description = template.getattr("description")?;
        let description = description.extract::<&str>()?;
        let updates = PyDict::new(py);
        updates.set_item("label", label)?;
        updates.set_item("fields", (catalogue.getattr(field)?, &u, &v))?;
        updates.set_item("contour_fields", (&pressure,))?;
        updates.set_item("contour", &isobars)?;
        updates.set_item("wind", true)?;
        updates.set_item(
            "description",
            format!("{description} Mean sea-level pressure is contoured every 2 hPa, with 10 m wind barbs in knots."),
        )?;
        products.push(replace.call((template,), Some(&updates))?.unbind());
    }
    for spec in &SURFACE_WIND_WINDOW_SPECS {
        products.push(spc_window_product(py, &catalogue, spec)?);
    }
    products.push(qpf_ptype_product(py, &catalogue)?);
    for spec in &PRECIPITATION_WINDOW_SPECS {
        products.push(spc_window_product(py, &catalogue, spec)?);
    }
    let winds = shared.get_item("hgt-wind-700")?.getattr("fields")?;
    let water = PyDict::new(py);
    water.set_item(
        "fields",
        (
            catalogue.getattr("F_PWAT")?,
            winds.get_item(0)?,
            winds.get_item(1)?,
        ),
    )?;
    water.set_item("wind", true)?;
    water.set_item(
        "description",
        "Total water vapour in the atmospheric column, expressed as inches of liquid water, with 700 mb wind barbs in knots.",
    )?;
    products.push(
        replace
            .call((shared.get_item("pwat")?,), Some(&water))?
            .unbind(),
    );
    for spec in &WINTER_WINDOW_SPECS {
        products.push(spc_window_product(py, &catalogue, spec)?);
    }
    for spec in &RADAR_WINDOW_SPECS {
        products.push(spc_window_product(py, &catalogue, spec)?);
    }
    for spec in [
        SpcCapeSpec {
            key: "sbcape",
            label: "Surface-Based CAPE Min/Mean/Max",
            chip: "SBCAPE",
            field_name: "sbcape",
            level: "surface",
            variants: Some(SBCAPE_VARIANTS),
            description: "Surface-based CAPE (ensemble minimum, mean, or maximum) in J/kg, with 0-6 km mean bulk shear wind barbs in knots.",
        },
        SpcCapeSpec {
            key: "mucape",
            label: "Most-Unstable CAPE Mean",
            chip: "MUCAPE",
            field_name: "mucape",
            level: "255-0 mb above ground",
            variants: None,
            description: "Most-unstable ensemble-mean CAPE in J/kg, with 0-6 km mean bulk shear wind barbs in knots.",
        },
    ] {
        products.push(spc_cape_product(py, &catalogue, &spec)?);
    }
    products.push(shared.get_item("srh-0-3km")?.unbind());
    let srh01_caveat = PyDict::new(py);
    srh01_caveat.set_item(
        "caveat",
        "Uses SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) when published; can publish after other REFS fields.",
    )?;
    products.push(
        replace
            .call((shared.get_item("srh-0-1km")?,), Some(&srh01_caveat))?
            .unbind(),
    );
    for (key, srh_attr, layer, derive) in [
        (
            "ehi-0-1km",
            "F_SRH01",
            "0-1 km",
            wrap_pyfunction!(derive_refs_member_ehi_0_1km, py)?,
        ),
        (
            "ehi-0-3km",
            "F_SRH03",
            "0-3 km",
            wrap_pyfunction!(derive_refs_member_ehi_0_3km, py)?,
        ),
    ] {
        let ehi_updates = PyDict::new(py);
        ehi_updates.set_item(
            "fields",
            (catalogue.getattr("F_SBCAPE")?, catalogue.getattr(srh_attr)?),
        )?;
        ehi_updates.set_item("derive", derive)?;
        ehi_updates.set_item(
            "description",
            format!("Surface-based CAPE times {layer} SRH (ensemble means), scaled by 160000."),
        )?;
        ehi_updates.set_item(
            "caveat",
            format!("Derived from SPC's 11-member REFS ensemble-mean surface-based CAPE and {layer} SRH (not an average of member EHIs); can publish after other REFS fields."),
        )?;
        products.push(
            replace
                .call((shared.get_item(key)?,), Some(&ehi_updates))?
                .unbind(),
        );
    }
    let scp_updates = PyDict::new(py);
    scp_updates.set_item(
        "description",
        "Fixed-layer supercell composite computed from ensemble-mean most-unstable CAPE, 0-3 km SRH, and 0-6 km bulk shear.",
    )?;
    scp_updates.set_item(
        "caveat",
        "Fixed-layer form derived from SPC's 11-member REFS ensemble-mean MUCAPE, 0-3 km SRH, and 0-6 km shear (not an average of member SCPs); can publish after other REFS fields.",
    )?;
    products.push(
        replace
            .call((shared.get_item("scp")?,), Some(&scp_updates))?
            .unbind(),
    );
    let stp_updates = PyDict::new(py);
    stp_updates.set_item(
        "fields",
        (catalogue
            .getattr("FieldSpec")?
            .call1(("stp", "sfc", "STP", "surface"))?,),
    )?;
    stp_updates.set_item("derive", catalogue.getattr("_single")?.call1(("stp",))?)?;
    stp_updates.set_item(
        "description",
        "Fixed-layer significant tornado parameter ensemble mean combining surface-based CAPE and CIN, LCL height, 0-1 km SRH, and 0-6 km shear.",
    )?;
    stp_updates.set_item(
        "caveat",
        "Fixed-layer form from SPC's 11-member REFS ensemble (HRRR, RRFS, and REFS members) when published; can publish after other REFS fields.",
    )?;
    products.push(
        replace
            .call((shared.get_item("stp")?,), Some(&stp_updates))?
            .unbind(),
    );
    products.extend(super::grefs::catalogue(py)?);
    Ok(products)
}

#[pyfunction]
fn refs_grib_url(run: &Bound<'_, PyDateTime>, hour: u32) -> String {
    let (year, month, day, cycle) = (
        run.get_year(),
        run.get_month(),
        run.get_day(),
        run.get_hour(),
    );
    let origin = *crate::nomads::ORIGIN;
    format!(
        "{origin}/pub/data/nccf/com/refs/prod/refs.{year:04}{month:02}{day:02}/{cycle:02}/ensprod/refs.t{cycle:02}z.mean.f{hour:02}.conus.grib2"
    )
}

type RefsInventoryIndex =
    std::collections::HashMap<String, std::collections::HashMap<String, Vec<String>>>;

struct IndexedRows<'py> {
    by_var: RefsInventoryIndex,
    field_spec_cls: Bound<'py, PyAny>,
}

fn wildcard_star_match(text: &str, pattern: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(rest) = text.strip_prefix(first) else {
        return false;
    };
    let Some(last) = parts.next_back() else {
        return text == first;
    };
    let Some(mut middle) = rest.strip_suffix(last) else {
        return false;
    };
    for part in parts {
        if part.is_empty() {
            continue;
        }
        let Some(pos) = middle.find(part) else {
            return false;
        };
        middle = &middle[pos + part.len()..];
    }
    true
}

fn refs_forecast_matches<'py>(
    py: Python<'py>,
    fnmatchcase: &mut Option<Bound<'py, PyAny>>,
    row_forecast: &str,
    spec_forecast: &str,
) -> PyResult<bool> {
    if spec_forecast.is_empty() {
        return Ok(!row_forecast.contains(" max ")
            && !row_forecast.contains(" min ")
            && !row_forecast.contains(" ave ")
            && !row_forecast.contains(" acc "));
    }
    if !spec_forecast.contains('*') {
        return Ok(row_forecast.contains(spec_forecast));
    }
    if !spec_forecast.contains(['?', '[']) {
        return Ok(wildcard_star_match(row_forecast, spec_forecast));
    }
    let matcher = match fnmatchcase {
        Some(matcher) => matcher,
        None => {
            let imported = PyModule::import(py, "fnmatch")?.getattr("fnmatchcase")?;
            fnmatchcase.insert(imported)
        }
    };
    matcher.call1((row_forecast, spec_forecast))?.is_truthy()
}

fn build_refs_inventory_index<'py>(
    py: Python<'py>,
    rows: &Bound<'py, PyAny>,
    inventory_row_type: &Bound<'py, PyAny>,
) -> PyResult<Option<IndexedRows<'py>>> {
    let attr_variable = pyo3::intern!(py, "variable");
    let attr_level = pyo3::intern!(py, "level");
    let attr_forecast = pyo3::intern!(py, "forecast");
    let expected_type = inventory_row_type.as_ptr();
    let mut by_var = RefsInventoryIndex::new();
    for item in rows.try_iter()? {
        let row = item?;
        if row.get_type().as_ptr() != expected_type {
            return Ok(None);
        }
        let variable_obj = row.getattr(attr_variable)?;
        let level_obj = row.getattr(attr_level)?;
        let forecast_obj = row.getattr(attr_forecast)?;
        let (Ok(variable), Ok(level), Ok(forecast)) = (
            variable_obj.extract::<&str>(),
            level_obj.extract::<&str>(),
            forecast_obj.extract::<&str>(),
        ) else {
            return Ok(None);
        };
        let forecasts = if let Some(levels) = by_var.get_mut(variable) {
            if let Some(list) = levels.get_mut(level) {
                list
            } else {
                levels.entry(level.to_owned()).or_default()
            }
        } else {
            by_var
                .entry(variable.to_owned())
                .or_default()
                .entry(level.to_owned())
                .or_default()
        };
        if !forecasts.iter().any(|existing| existing == forecast) {
            forecasts.push(forecast.to_owned());
        }
    }
    let field_spec_cls = PyModule::import(py, "sharpmod.providers.hrrr_products")?
        .getattr(pyo3::intern!(py, "FieldSpec"))?;
    Ok(Some(IndexedRows {
        by_var,
        field_spec_cls,
    }))
}

fn filter_available_refs_products(
    py: Python<'_>,
    products: Vec<Py<PyAny>>,
    rows: Option<&Py<PyAny>>,
    api: &Bound<'_, PyModule>,
    unavailable: &Bound<'_, PyAny>,
    locate: &Bound<'_, PyAny>,
) -> PyResult<Vec<Py<PyAny>>> {
    let attr_category = pyo3::intern!(py, "category");
    let attr_key = pyo3::intern!(py, "key");
    let attr_all_fields = pyo3::intern!(py, "all_fields");
    let attr_variable = pyo3::intern!(py, "variable");
    let attr_level = pyo3::intern!(py, "level");
    let attr_forecast = pyo3::intern!(py, "forecast");
    let inventory_row_type = api.getattr(pyo3::intern!(py, "InventoryRow"))?;

    let mut row_index: Option<Option<IndexedRows<'_>>> = None;
    let mut fnmatchcase: Option<Bound<'_, PyAny>> = None;
    let mut available = Vec::with_capacity(products.len());
    'products: for product in products {
        let entry = product.bind(py);
        if entry.getattr(attr_category)?.extract::<&str>()? == "Guidance"
            || super::refs_zarr::is_zarr_product(entry.getattr(attr_key)?.extract::<&str>()?)
        {
            available.push(product);
            continue;
        }
        let Some(rows) = rows else { continue };
        let rows_bound = rows.bind(py);
        for field in entry.getattr(attr_all_fields)?.try_iter()? {
            let field = field?;
            let indexed = match &row_index {
                Some(cached) => cached.as_ref(),
                None => {
                    let built = build_refs_inventory_index(py, rows_bound, &inventory_row_type)?;
                    row_index.insert(built).as_ref()
                }
            };
            if let Some(indexed) =
                indexed.filter(|cached| field.get_type().is(&cached.field_spec_cls))
            {
                let variable_obj = field.getattr(attr_variable)?;
                let level_obj = field.getattr(attr_level)?;
                let spec_forecast_obj = field.getattr(attr_forecast)?;
                if let (Ok(variable), Ok(level), Ok(spec_forecast)) = (
                    variable_obj.extract::<&str>(),
                    level_obj.extract::<&str>(),
                    spec_forecast_obj.extract::<&str>(),
                ) {
                    let Some(forecasts) = indexed
                        .by_var
                        .get(variable)
                        .and_then(|levels| levels.get(level))
                    else {
                        continue 'products;
                    };
                    let mut matched = false;
                    for row_forecast in forecasts {
                        if refs_forecast_matches(py, &mut fnmatchcase, row_forecast, spec_forecast)?
                        {
                            matched = true;
                            break;
                        }
                    }
                    if !matched {
                        continue 'products;
                    }
                    continue;
                }
            }
            match locate.call1((rows_bound, field)) {
                Ok(_) => {}
                Err(error) if error.is_instance(py, unavailable) => continue 'products,
                Err(error) => return Err(error),
            }
        }
        available.push(product);
    }
    Ok(available)
}

#[pyfunction]
fn available_refs_map_products(
    py: Python<'_>,
    products: Vec<Py<PyAny>>,
    run: &Bound<'_, PyDateTime>,
    hour: u32,
    timeout: f64,
) -> PyResult<Vec<Py<PyAny>>> {
    let url = refs_grib_url(run, hour);
    let api = PyModule::import(py, "sharpmod.providers.hrrr_field")?;
    let unavailable = api.getattr("HrrrFieldUnavailable")?;
    let locate = api.getattr("locate")?;
    let rows = match super::inventory::fetch(py, &url, timeout, None) {
        Ok((rows, _)) => Some(rows),
        Err(error) if error.is_instance(py, &unavailable) => None,
        Err(error) => return Err(error),
    };
    filter_available_refs_products(py, products, rows.as_ref(), &api, &unavailable, &locate)
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(refs_grib_url, module)?)?;
    module.add_function(wrap_pyfunction!(available_refs_map_products, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_use_the_operational_mean_stream_and_two_digit_forecast_hours() {
        Python::initialize();
        Python::attach(|py| {
            let run = PyDateTime::new(py, 2026, 11, 22, 6, 0, 0, 0, None).unwrap();
            assert_eq!(
                refs_grib_url(&run, 1),
                format!("{}/pub/data/nccf/com/refs/prod/refs.20261122/06/ensprod/refs.t06z.mean.f01.conus.grib2", *crate::nomads::ORIGIN)
            );
            assert!(refs_grib_url(&run, 60).ends_with("refs.t06z.mean.f60.conus.grib2"));
        });
    }

    #[test]
    fn parity_refs_filter_and_wildcards_match_verbatim_locate_across_unicode_and_globs() {
        fn filter_ref(
            py: Python<'_>,
            products: Vec<Py<PyAny>>,
            rows: Option<&Py<PyAny>>,
            unavailable: &Bound<'_, PyAny>,
            locate: &Bound<'_, PyAny>,
        ) -> PyResult<Vec<Py<PyAny>>> {
            let mut available = Vec::with_capacity(products.len());
            'products: for product in products {
                let entry = product.bind(py);
                if entry.getattr("category")?.extract::<&str>()? == "Guidance"
                    || crate::model_map_fields::refs_zarr::is_zarr_product(
                        entry.getattr("key")?.extract::<&str>()?,
                    )
                {
                    available.push(product);
                    continue;
                }
                let Some(rows) = rows else { continue };
                for field in entry.getattr("all_fields")?.try_iter()? {
                    match locate.call1((rows.bind(py), field?)) {
                        Ok(_) => {}
                        Err(error) if error.is_instance(py, unavailable) => continue 'products,
                        Err(error) => return Err(error),
                    }
                }
                available.push(product);
            }
            Ok(available)
        }

        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let fnmatchcase = PyModule::import(py, "fnmatch")?.getattr("fnmatchcase")?;
            for pattern in [
                "*",
                "**",
                "0-* acc fcst",
                "*hour*fcst*",
                "prefix*mid*suffix",
                "alpha*beta*gamma",
                "*trailing\n",
                "exact*exact",
            ] {
                for candidate in [
                    "",
                    "0-6 hour acc fcst",
                    "10-11 hour acc fcst",
                    "0-12\nhour acc fcst",
                    "prefix---mid---mid---suffix",
                    "alpha--mid--beta--gamma",
                    "line1\ntrailing\n",
                    "exact",
                    "exactexact",
                ] {
                    let expected: bool = fnmatchcase.call1((candidate, pattern))?.extract()?;
                    assert_eq!(
                        wildcard_star_match(candidate, pattern),
                        expected,
                        "pattern={pattern:?} candidate={candidate:?}"
                    );
                }
            }

            let api = PyModule::import(py, "sharpmod.providers.hrrr_field")?;
            let unavailable = api.getattr("HrrrFieldUnavailable")?;
            let locate = api.getattr("locate")?;
            let row_cls = api.getattr("InventoryRow")?;
            let hrrr_products = PyModule::import(py, "sharpmod.providers.hrrr_products")?;
            let field_spec = hrrr_products.getattr("FieldSpec")?;
            let replace = PyModule::import(py, "dataclasses")?.getattr("replace")?;

            let mut products = catalogue(py)?;
            let special_specs = [
                ("glob-bracket", "APCP", "surface", "0-[1-9]* acc fcst"),
                ("unicode-lvl", "TMP", "2 m — Δθe surface", ""),
                ("inst-rejects-acc", "ASNOW", "surface", ""),
            ];
            let base_template = hrrr_products.getattr("PRODUCTS")?.get_item("pwat")?;
            for (k, var, lvl, fcst) in special_specs {
                let fs = field_spec.call1((k, "sfc", var, lvl, fcst))?;
                let kw = PyDict::new(py);
                kw.set_item("key", k)?;
                kw.set_item("fields", (fs,))?;
                products.push(replace.call((&base_template,), Some(&kw))?.unbind());
            }

            let raw_rows = [
                (1, 0, 100, "HGT", "500 mb", "6 hour fcst"),
                (2, 100, 100, "UGRD", "500 mb", "6 hour fcst"),
                (3, 200, 100, "VGRD", "500 mb", "6 hour fcst"),
                (4, 300, 100, "TMP", "2 m above ground", "6 hour fcst"),
                (5, 400, 100, "MSLET", "mean sea level", "6 hour fcst"),
                (6, 500, 100, "UGRD", "10 m above ground", "6 hour fcst"),
                (7, 600, 100, "VGRD", "10 m above ground", "6 hour fcst"),
                (8, 700, 100, "APCP", "surface", "0-6 hour acc fcst"),
                (9, 800, 100, "APCP", "surface", "0-6 hour acc fcst"),
                (10, 900, 100, "ASNOW", "surface", "0-6 hour acc fcst"),
                (11, 1000, 100, "TMP", "2 m — Δθe surface", "6 hour fcst"),
            ];
            let py_rows = PyTuple::new(
                py,
                raw_rows
                    .iter()
                    .map(|&(i, off, len, v, l, f)| row_cls.call1((i, off, len, v, l, f)))
                    .collect::<PyResult<Vec<_>>>()?,
            )?
            .into_any()
            .unbind();

            for maybe_rows in [None, Some(&py_rows)] {
                let p_ref: Vec<Py<PyAny>> = products.iter().map(|p| p.clone_ref(py)).collect();
                let p_opt: Vec<Py<PyAny>> = products.iter().map(|p| p.clone_ref(py)).collect();
                let out_ref = filter_ref(py, p_ref, maybe_rows, &unavailable, &locate)?;
                let out_opt = filter_available_refs_products(
                    py,
                    p_opt,
                    maybe_rows,
                    &api,
                    &unavailable,
                    &locate,
                )?;
                let keys_ref: Vec<String> = out_ref
                    .iter()
                    .map(|p| p.bind(py).getattr("key")?.extract())
                    .collect::<PyResult<_>>()?;
                let keys_opt: Vec<String> = out_opt
                    .iter()
                    .map(|p| p.bind(py).getattr("key")?.extract())
                    .collect::<PyResult<_>>()?;
                assert_eq!(keys_opt, keys_ref);
                for (a, b) in out_ref.iter().zip(&out_opt) {
                    assert_eq!(a.as_ptr(), b.as_ptr());
                }
            }
            Ok(())
        })
        .unwrap();
    }
}
