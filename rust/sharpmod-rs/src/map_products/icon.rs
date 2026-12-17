//! DWD ICON Global map products over the provider's decoded ingredient grids.

use super::{
    derive_refs_member_lcl,
    palettes::{lcl_stops, LCL_TICKS},
    pressure_product, ptype,
};
use crate::numeric_grid;
use pyo3::{
    exceptions::PyKeyError,
    prelude::*,
    types::{PyDict, PyTuple},
};
use rayon::prelude::*;

const MS_TO_KT: f64 = 3600.0 / 1852.0;
const MS_TO_MPH: f64 = 3600.0 / 1609.344;

// One pixel sample from the interior of each 1 mph swatch, from 14 to 75 mph.
const GUST_COLOURS: [&str; 62] = [
    "#ffffff", "#f0f8ff", "#dbf0fe", "#c6e7fd", "#b1dffc", "#9cd6fb", "#87cefa", "#81b7f1",
    "#7ba0e8", "#7688df", "#7071d6", "#6a5acd", "#8366d0", "#9c72d3", "#b47ed6", "#cd8ad9",
    "#e696dc", "#e08ad6", "#da7ed0", "#d472ca", "#ce66c4", "#c85abe", "#c04cb6", "#b83eae",
    "#b030a6", "#a8229e", "#a01496", "#a81080", "#b00c6a", "#b80854", "#c0043e", "#c80028",
    "#cc082c", "#d01030", "#d41834", "#d82038", "#dc283c", "#e03040", "#e43844", "#e84048",
    "#ec484c", "#f05050", "#f27054", "#f49058", "#f6b05c", "#f8d060", "#faf064", "#f4e65e",
    "#eedc58", "#e8d252", "#e2c84c", "#dcbe46", "#d6b440", "#d0aa3a", "#caa034", "#c4962e",
    "#be8c28", "#b88222", "#b2781c", "#ac6e16", "#a66410", "#a05a0a",
];

fn gust_stops() -> impl Iterator<Item = (u8, &'static str)> {
    // Close the last band so the legend shows the full 75 mph swatch.
    let last_colour = GUST_COLOURS[GUST_COLOURS.len() - 1];
    (14..=76).zip(GUST_COLOURS.into_iter().chain([last_colour]))
}

const WW_UNCLASSIFIED: u8 = u8::MAX;
const WW_PTYPE_OFFSET: [u8; 46] = {
    let mut table = [WW_UNCLASSIFIED; 46];
    let mut code = 51usize;
    while code <= 96 {
        table[code - 51] = match code as u8 {
            51 | 53 | 55 | 61 | 63 | 65 | 80..=82 => 0,
            71 | 73 | 75 | 77 | 85 | 86 => 10,
            56 | 57 | 66 | 67 => 20,
            68 | 69 | 79 | 83 | 84 | 95 | 96 => 30,
            _ => WW_UNCLASSIFIED,
        };
        code += 1;
    }
    table
};

#[inline]
fn precip_type_rate([accum_mm3h, ww]: [f64; 2]) -> f64 {
    if !(51.0..=96.0).contains(&ww) {
        return f64::NAN;
    }
    let code = ww as u8;
    if f64::from(code) != ww {
        return f64::NAN;
    }
    // DWD ICON Table 6.1 mixes rain/snow/ice pellets alongside thunderstorms
    // whose phase is unspecified; the legend names that fourth group Mix.
    let offset = WW_PTYPE_OFFSET[usize::from(code - 51)];
    if offset == WW_UNCLASSIFIED {
        return f64::NAN;
    }
    // The plan reduces TOT_PREC run totals to millimetres over the trailing 3 h.
    ptype::encode_ptype_rate(accum_mm3h / (3.0 * 25.4), f64::from(offset))
}

#[inline]
fn shear_sfc_500_kt([u10, v10, u500, v500]: [f64; 4]) -> f64 {
    let du = u500 - u10;
    let dv = v500 - v10;
    let magnitude = (du * du + dv * dv).sqrt();
    if magnitude.is_finite() {
        magnitude * MS_TO_KT
    } else {
        f64::NAN
    }
}

fn derive_cells<const N: usize>(
    py: Python<'_>,
    fields: &Bound<'_, PyDict>,
    names: [&str; N],
    evaluate: impl Fn([f64; N]) -> f64 + Sync,
) -> PyResult<Py<PyAny>> {
    let inputs = names
        .into_iter()
        .map(|name| {
            fields
                .get_item(name)?
                .ok_or_else(|| PyKeyError::new_err(format!("decoded field {name} is missing")))?
                .extract()
        })
        .collect::<PyResult<_>>()?;
    let grids = numeric_grid::broadcast(inputs)?;
    let values = py.detach(|| {
        (0..grids.cells)
            .into_par_iter()
            .with_min_len(4096)
            .map(|cell| {
                evaluate(std::array::from_fn(|field| {
                    grids.buffers[field].value(cell)
                }))
            })
            .collect()
    });
    let single = grids.buffers.iter().all(numeric_grid::Buffer::single);
    Ok(numeric_grid::output(py, &grids.shape, values, single))
}

#[pyfunction]
fn derive_prate_ptype(py: Python<'_>, fields: &Bound<'_, PyDict>) -> PyResult<Py<PyAny>> {
    derive_cells(py, fields, ["prate3h", "ww"], precip_type_rate)
}

#[pyfunction]
fn derive_shear_sfc_500(py: Python<'_>, fields: &Bound<'_, PyDict>) -> PyResult<Py<PyAny>> {
    derive_cells(
        py,
        fields,
        ["u10", "v10", "ugrd500", "vgrd500"],
        shear_sfc_500_kt,
    )
}

#[pyfunction]
fn derive_gust_mph(py: Python<'_>, fields: &Bound<'_, PyDict>) -> PyResult<Py<PyAny>> {
    derive_cells(py, fields, ["gust"], |[gust]| gust * MS_TO_MPH)
}

pub(crate) fn catalogue(py: Python<'_>) -> PyResult<Vec<Py<PyAny>>> {
    let source = PyModule::import(py, "sharpmod.providers.hrrr_products")?;
    let shared = source.getattr("PRODUCTS")?;
    let field_spec = source.getattr("FieldSpec")?;
    let product = source.getattr("HrrrProduct")?;
    let palette = source.getattr("Palette")?;
    let replace = PyModule::import(py, "dataclasses")?.getattr("replace")?;
    let u10 = source.getattr("F_U10")?;
    let v10 = source.getattr("F_V10")?;

    let mut products = Vec::with_capacity(21);
    // The provider supplies hgt* in geopotential metres for the shared diagnostics.
    for key in ["hgt-wind-500", "hgt-wind-700", "hgt-wind-850"] {
        products.push(shared.get_item(key)?.unbind());
    }
    products.push(
        source
            .call_method1("_height_wind_product", (925,))?
            .unbind(),
    );
    for key in ["tmp-2m", "dpt-2m", "rh-2m", "thetae-2m"] {
        products.push(shared.get_item(key)?.unbind());
    }

    let mslp = pressure_product(py, "PRMSL", None)?;
    let mslp = mslp.bind(py);
    let updates = PyDict::new(py);
    updates.set_item("label", "Mean Sea-level Pressure, 10 m Wind")?;
    updates.set_item("fields", (mslp.getattr("fields")?.get_item(0)?, &u10, &v10))?;
    updates.set_item("wind", true)?;
    updates.set_item(
        "description",
        "Mean sea-level pressure with isobars every 4 hPa and 10 m wind barbs in knots.",
    )?;
    updates.set_item("caveat", "Uses DWD's native PMSL field.")?;
    products.push(replace.call((mslp,), Some(&updates))?.unbind());

    let updates = PyDict::new(py);
    updates.set_item("key", "prate-ptype")?;
    updates.set_item(
        "label",
        "Precipitation Type, 3-h Avg Rate, 1000-500 mb Thickness",
    )?;
    updates.set_item("chip", "P-Type / 3h Rate + Thick")?;
    updates.set_item("category", "Precipitation")?;
    updates.set_item(
        "fields",
        (
            field_spec.call1(("prate3h", "sfc", "APCP", "surface"))?,
            field_spec.call1(("ww", "sfc", "WW", "surface"))?,
        ),
    )?;
    updates.set_item("derive", wrap_pyfunction!(derive_prate_ptype, py)?)?;
    updates.set_item(
        "palette",
        ptype::rate_palette(&source, "in/h", ["Rain", "Snow", "Frzr", "Mix"])?,
    )?;
    updates.set_item("contour", ptype::sea_level_contour(&source, 2.0)?)?;
    updates.set_item(
        "contour_fields",
        (
            field_spec.call1(("mslp", "sfc", "PRMSL", "mean sea level"))?,
            field_spec.call1(("hgt500", "prs", "HGT", "500 mb"))?,
            field_spec.call1(("hgt1000", "prs", "HGT", "1000 mb"))?,
        ),
    )?;
    updates.set_item("thickness_interval", 6.0)?;
    updates.set_item("max_hours", 3)?;
    updates.set_item(
        "description",
        "Average liquid-equivalent precipitation rate in inches per hour over the three hours \
         ending at the selected forecast time, shaded by the DWD WW precipitation phase, with \
         2 hPa mean sea-level isobars and 1000-500 mb thickness lines.",
    )?;
    updates.set_item(
        "caveat",
        "Uses the difference between DWD TOT_PREC run totals over the trailing 3 h with the \
         final hour's WW phase code; PMSL supplies the isobars and FI at 500 and 1000 hPa the \
         thickness (published in geopotential metres). Mix marks mixed rain/snow, ice pellets, \
         mixed showers (WW 68/69/79/83/84), and wet thunderstorms (WW 95/96). Available from F003.",
    )?;
    products.push(product.call((), Some(&updates))?.unbind());

    let apcp = shared.get_item("apcp")?;
    let single = source.getattr("_single")?;
    let mm_to_in = source.getattr("mm_to_in")?;
    for hours in [6, 24, 48, 120] {
        let name = format!("qpf{hours}h");
        let label = format!("{hours}-h QPF");
        let spec = field_spec.call1((&name, "sfc", "APCP", "surface"))?;
        let updates = PyDict::new(py);
        updates.set_item("key", format!("qpf-{hours}h"))?;
        updates.set_item("label", &label)?;
        updates.set_item("chip", &label)?;
        updates.set_item("fields", (spec,))?;
        updates.set_item("derive", single.call1((&name, &mm_to_in))?)?;
        updates.set_item("max_hours", hours)?;
        updates.set_item("description", format!("Liquid-equivalent precipitation over the {hours} hours ending at the selected forecast time, in inches."))?;
        updates.set_item("caveat", format!("Uses the difference between DWD TOT_PREC run totals. Available from F{hours:03} when both endpoints are published."))?;
        products.push(replace.call((&apcp,), Some(&updates))?.unbind());
    }
    let updates = PyDict::new(py);
    updates.set_item("label", "Total QPF")?;
    updates.set_item("chip", "Total QPF")?;
    updates.set_item(
        "caveat",
        "Uses DWD TOT_PREC, the liquid-equivalent total since F000.",
    )?;
    products.push(replace.call((&apcp,), Some(&updates))?.unbind());

    for key in ["pwat", "lapse-700-500"] {
        products.push(shared.get_item(key)?.unbind());
    }
    let updates = PyDict::new(py);
    updates.set_item(
        "fields",
        (field_spec.call1(("mlcape", "sfc", "CAPE", "mixed layer"))?,),
    )?;
    updates.set_item("description", "Mixed-layer convective available potential energy from DWD's native CAPE_ML field, in J/kg.")?;
    products.push(
        replace
            .call((shared.get_item("mlcape")?,), Some(&updates))?
            .unbind(),
    );

    let options = PyDict::new(py);
    options.set_item("stepped", true)?;
    options.set_item("ticks", PyTuple::new(py, LCL_TICKS)?)?;
    let lcl_palette = palette.call((PyTuple::new(py, lcl_stops())?, "m"), Some(&options))?;
    let updates = PyDict::new(py);
    updates.set_item("key", "lcl")?;
    updates.set_item("label", "Surface-Based LCL Height")?;
    updates.set_item("chip", "SBLCL")?;
    updates.set_item("category", "Instability")?;
    updates.set_item(
        "fields",
        (source.getattr("F_TMP2M")?, source.getattr("F_DPT2M")?),
    )?;
    updates.set_item("derive", wrap_pyfunction!(derive_refs_member_lcl, py)?)?;
    updates.set_item("palette", lcl_palette)?;
    updates.set_item(
        "description",
        "Lifting condensation level height above ground for a surface-based parcel, in metres.",
    )?;
    updates.set_item(
        "caveat",
        "Estimated from 2 m temperature and dewpoint depression at 125 m/K.",
    )?;
    products.push(product.call((), Some(&updates))?.unbind());

    let winds_500 = shared.get_item("hgt-wind-500")?.getattr("fields")?;
    let updates = PyDict::new(py);
    updates.set_item("key", "shear-sfc-500")?;
    updates.set_item("label", "Bulk Shear: Surface-500 mb")?;
    updates.set_item("chip", "Sfc-500 Shr")?;
    updates.set_item(
        "fields",
        (u10, v10, winds_500.get_item(0)?, winds_500.get_item(1)?),
    )?;
    updates.set_item("derive", wrap_pyfunction!(derive_shear_sfc_500, py)?)?;
    updates.set_item(
        "description",
        "Magnitude of the vector wind difference between 10 m above ground and 500 mb, in knots.",
    )?;
    products.push(
        replace
            .call((shared.get_item("shear-0-6km")?,), Some(&updates))?
            .unbind(),
    );

    let options = PyDict::new(py);
    options.set_item("stepped", true)?;
    options.set_item("floor", 15)?;
    options.set_item("ticks", PyTuple::new(py, (15u8..=75).step_by(5))?)?;
    options.set_item("display", "fixed")?;
    let gust_palette = palette.call(
        (PyTuple::new(py, gust_stops().collect::<Vec<_>>())?, "mph"),
        Some(&options),
    )?;
    let updates = PyDict::new(py);
    updates.set_item("key", "gust-6h-max")?;
    updates.set_item("label", "6-h Maximum 10 m Wind Gust")?;
    updates.set_item("chip", "6-h Max Gust")?;
    updates.set_item(
        "fields",
        (field_spec.call1(("gust", "sfc", "GUST", "10 m above ground", "max fcst"))?,),
    )?;
    updates.set_item("derive", wrap_pyfunction!(derive_gust_mph, py)?)?;
    updates.set_item("palette", gust_palette)?;
    updates.set_item("max_hours", 6)?;
    updates.set_item(
        "description",
        "Maximum wind gust at 10 m above ground over the preceding six hours, in mph.",
    )?;
    updates.set_item(
        "caveat",
        "Available from F006 when six complete trailing hourly DWD VMAX_10M maxima are published.",
    )?;
    products.push(
        replace
            .call((shared.get_item("gust")?,), Some(&updates))?
            .unbind(),
    );

    Ok(products)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precipitation_uses_ww_phase_and_liquid_equivalent_inches_per_hour() {
        // 7.62 mm over the trailing 3 h is 0.1 in/h.
        let accum = 0.1 * 3.0 * 25.4;
        for (codes, offset) in [
            (
                &[51.0, 53.0, 55.0, 61.0, 63.0, 65.0, 80.0, 81.0, 82.0][..],
                0.0,
            ),
            (&[71.0, 73.0, 75.0, 77.0, 85.0, 86.0][..], 10.0),
            (&[56.0, 57.0, 66.0, 67.0][..], 20.0),
            (&[68.0, 69.0, 79.0, 83.0, 84.0, 95.0, 96.0][..], 30.0),
        ] {
            for &ww in codes {
                let encoded = precip_type_rate([accum, ww]);
                assert!((encoded - (offset + 0.1004)).abs() < 1e-9, "WW {ww}");
            }
        }
    }

    #[test]
    fn precipitation_masks_unclassified_weather_and_keeps_heavy_rates_in_their_band() {
        // 0.762 mm over 3 h is exactly the 0.01 in/h shading floor.
        let threshold = 0.01 * 3.0 * 25.4;
        for ww in [
            0.0,
            2.0,
            10.0,
            45.0,
            48.0,
            61.5,
            99.0,
            255.0,
            f64::NAN,
            f64::INFINITY,
        ] {
            assert!(precip_type_rate([threshold, ww]).is_nan(), "WW {ww}");
        }
        for accum in [-1.0, 0.0, threshold / 2.0, f64::NAN, f64::INFINITY] {
            assert!(precip_type_rate([accum, 61.0]).is_nan());
            assert!(precip_type_rate([accum, 95.0]).is_nan());
        }
        assert!(precip_type_rate([threshold, 73.0]) >= 10.01);
        assert!(precip_type_rate([1.0 * 3.0 * 25.4, 73.0]) < 20.0);
    }

    #[test]
    fn shear_uses_the_vector_difference_in_knots() {
        assert!((shear_sfc_500_kt([3.0, 4.0, 6.0, 8.0]) - 9.719_222_462).abs() < 1e-9);
        assert_eq!(shear_sfc_500_kt([3.0, 4.0, 3.0, 4.0]), 0.0);
        assert!(shear_sfc_500_kt([3.0, f64::NAN, 6.0, 8.0]).is_nan());
    }

    #[test]
    fn gust_palette_preserves_sampled_mph_bands() {
        let stops: Vec<_> = gust_stops().collect();
        assert_eq!(stops.len(), 63);
        for (mph, colour) in [
            (14, "#ffffff"),
            (15, "#f0f8ff"),
            (16, "#dbf0fe"),
            (20, "#87cefa"),
            (25, "#6a5acd"),
            (30, "#e696dc"),
            (35, "#c85abe"),
            (40, "#a01496"),
            (45, "#c80028"),
            (50, "#dc283c"),
            (55, "#f05050"),
            (60, "#faf064"),
            (65, "#dcbe46"),
            (70, "#be8c28"),
            (75, "#a05a0a"),
            (76, "#a05a0a"),
        ] {
            assert_eq!(stops[usize::from(mph - 14)], (mph, colour));
        }
    }

    fn ref_precip_type_rate([accum_mm3h, ww]: [f64; 2]) -> f64 {
        if !ww.is_finite() || ww.fract() != 0.0 {
            return f64::NAN;
        }
        let offset = match ww as u8 {
            51 | 53 | 55 | 61 | 63 | 65 | 80..=82 => 0.0,
            71 | 73 | 75 | 77 | 85 | 86 => 10.0,
            56 | 57 | 66 | 67 => 20.0,
            68 | 69 | 79 | 83 | 84 | 95 | 96 => 30.0,
            _ => return f64::NAN,
        };
        ptype::encode_ptype_rate(accum_mm3h / (3.0 * 25.4), offset)
    }

    #[test]
    fn optimized_icon_kernels_match_reference_to_bits() {
        for raw_ww in -300..=300 {
            for delta in [0.0, 0.5, 1e-12, -1e-12] {
                let ww = raw_ww as f64 + delta;
                assert_eq!(
                    precip_type_rate([10.0, ww]).to_bits(),
                    ref_precip_type_rate([10.0, ww]).to_bits(),
                    "ww={ww}"
                );
            }
        }
        for ww in [-0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX] {
            assert_eq!(
                precip_type_rate([10.0, ww]).to_bits(),
                ref_precip_type_rate([10.0, ww]).to_bits()
            );
        }
        for [u10, v10, u500, v500] in [
            [3.0, 4.0, 6.0, 8.0],
            [3.0, 4.0, 3.0, 4.0],
            [-0.0, 0.0, -0.0, 0.0],
            [0.0, 0.0, 1e200, 1e200],
            [0.0, f64::NAN, 1.0, 2.0],
            [0.0, f64::INFINITY, 1.0, 2.0],
        ] {
            let expected =
                crate::wind_layers::maximum_bulk_shear([&[u10], &[v10]], [&[u500], &[v500]])
                    .map_or(f64::NAN, |speed| speed * MS_TO_KT);
            assert_eq!(
                shear_sfc_500_kt([u10, v10, u500, v500]).to_bits(),
                expected.to_bits()
            );
        }
    }
}
