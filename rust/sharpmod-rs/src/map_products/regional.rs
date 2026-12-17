//! Match HRRR products to published regional records without changing their palettes.

use super::*;
use numpy::{
    ndarray::{ArrayViewD, IxDyn},
    PyReadonlyArrayDyn,
};
use pyo3::exceptions::PyValueError;
use rayon::prelude::*;

const SHEAR_LEVELS: [u16; 6] = [925, 850, 750, 650, 550, 450];

pub fn catalogue(py: Python<'_>, model: &str) -> PyResult<Vec<Py<PyAny>>> {
    let source = PyModule::import(py, "sharpmod.providers.hrrr_products")?;
    let shared = source.getattr("PRODUCTS")?;
    let replace = PyModule::import(py, "dataclasses")?.getattr("replace")?;
    if model == "rdps" {
        let mut products = super::gdps_catalogue(py)?;
        for product in &mut products {
            let entry = product.bind(py);
            let key = entry.getattr("key")?.extract::<String>()?;
            let updates = PyDict::new(py);
            if key == "cape" {
                updates.set_item("description", "CAPE published by RDPS, in J/kg.")?;
                updates.set_item("caveat", "Uses RDPS's native diagnostic; a mixed-layer or most-unstable parcel is not assumed.")?;
            } else if matches!(key.as_str(), "prate-frzr" | "prate-sleet" | "prate-snow") {
                updates.set_item("max_hours", 1)?;
                updates.set_item(
                    "description",
                    "Average liquid-equivalent rate in mm/h over the previous forecast hour.",
                )?;
                updates.set_item(
                    "caveat",
                    "Uses RDPS's published one-hour accumulation for this precipitation type.",
                )?;
            } else if key == "prate-ptype" {
                updates.set_item(
                    "caveat",
                    "Uses RDPS's 6-hour Rain/Snow/FreezingRain/IcePellets accumulations \
                     (native 6-hour rolling files every 6 hours, and 6-hour differences of \
                     run-total accumulations on intermediate hours from F006); the type with \
                     the largest accumulation is dominant, and Pressure_MSL plus HGT at 500 \
                     and 1000 mb supply the overlays.",
                )?;
            } else if matches!(key.as_str(), "apcp" | "prate") {
                updates.set_item("max_hours", 0)?;
            } else {
                continue;
            }
            *product = replace.call((entry,), Some(&updates))?.unbind();
        }
        return Ok(products);
    }
    let mut products = Vec::new();
    for entry in shared.call_method0("values")?.try_iter()? {
        let entry = entry?;
        let key = entry.getattr("key")?.extract::<String>()?;
        if matches!(
            key.as_str(),
            "ltng"
                | "stp"
                | "refd-1km-ptype"
                | "uh-0-3km"
                | "uh-0-3km-run"
                | "uh-2-5km-1h"
                | "uh-2-5km-3h"
                | "uh-2-5km-run"
        ) {
            continue;
        }
        if key != "shear-0-1km" {
            products.push(entry.unbind());
            continue;
        }
        let updates = PyDict::new(py);
        let spec = source.getattr("FieldSpec")?;
        let mut fields = vec![
            spec.call1(("sfchgt", "sfc", "HGT", "surface"))?.unbind(),
            spec.call1(("ugrd10", "sfc", "UGRD", "10 m above ground"))?
                .unbind(),
            spec.call1(("vgrd10", "sfc", "VGRD", "10 m above ground"))?
                .unbind(),
        ];
        for level in SHEAR_LEVELS {
            for variable in ["HGT", "UGRD", "VGRD"] {
                fields.push(
                    spec.call1((
                        format!("{}{level}", variable.to_lowercase()),
                        "prs",
                        variable,
                        format!("{level} mb"),
                    ))?
                    .unbind(),
                );
            }
        }
        updates.set_item("fields", PyTuple::new(py, fields)?)?;
        updates.set_item("derive", wrap_pyfunction!(derive_rap_shallow_shear, py)?)?;
        updates.set_item(
            "description",
            "Vector wind difference from 10 m to 1 km AGL, in knots.",
        )?;
        updates.set_item("caveat", "The 1 km wind is interpolated between pressure levels above the model terrain. The lower wind is at 10 m.")?;
        products.push(replace.call((entry,), Some(&updates))?.unbind());
    }
    Ok(products)
}

#[pyfunction]
fn derive_rap_shallow_shear<'py>(
    py: Python<'py>,
    fields: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyArrayDyn<f32>>> {
    let names =
        [
            "sfchgt".to_owned(),
            "ugrd10".to_owned(),
            "vgrd10".to_owned(),
        ]
        .into_iter()
        .chain(SHEAR_LEVELS.into_iter().flat_map(|level| {
            ["hgt", "ugrd", "vgrd"].map(move |prefix| format!("{prefix}{level}"))
        }));
    let mut grids = Vec::new();
    let mut shape = Vec::new();
    for name in names {
        let value = fields
            .get_item(&name)?
            .ok_or_else(|| PyKeyError::new_err(name))?;
        let grid = value.extract::<PyReadonlyArrayDyn<'_, f32>>()?;
        if grids.is_empty() {
            shape = grid.shape().to_vec();
        } else if grid.shape() != shape {
            return Err(PyValueError::new_err(
                "RAP shear grids must have equal dimensions",
            ));
        }
        grids.push(copy_shear_grid(grid.as_array()));
    }
    let values = py.detach(|| shallow_shear(&grids));
    Ok(ArrayD::from_shape_vec(IxDyn(&shape), values)
        .expect("preserved shear dimensions")
        .into_pyarray(py))
}

fn copy_shear_grid(view: ArrayViewD<'_, f32>) -> Vec<f32> {
    if let Some(values) = view.as_slice() {
        return values.to_vec();
    }
    // Strided inputs must line up by logical cell, even when only one
    // of the pressure levels has a different memory layout.
    let mut values = Vec::with_capacity(view.len());
    for row in view.rows() {
        values.extend(row.iter().copied());
    }
    values
}

#[inline]
fn shallow_shear_cell(grids: &[Vec<f32>], cell: usize) -> f32 {
    let (surface, u, v) = (grids[0][cell], grids[1][cell], grids[2][cell]);
    if surface.is_nan() {
        return f32::NAN;
    }
    let target = surface + 1000.0;
    let mut lower = (surface + 10.0, u, v);
    for level in 0..SHEAR_LEVELS.len() {
        let base = 3 + level * 3;
        let upper = (
            grids[base][cell],
            grids[base + 1][cell],
            grids[base + 2][cell],
        );
        // Below-ground and masked pressure levels never replace the surface anchor.
        if !upper.0.is_finite() || upper.0 <= surface + 10.0 {
            continue;
        }
        if lower.0 <= target && target <= upper.0 && upper.0 > lower.0 {
            let weight = (target - lower.0) / (upper.0 - lower.0);
            return ((lower.1 + weight * (upper.1 - lower.1) - u)
                .hypot(lower.2 + weight * (upper.2 - lower.2) - v))
                * 1.9438445;
        }
        lower = upper;
    }
    f32::NAN
}

fn shallow_shear(grids: &[Vec<f32>]) -> Vec<f32> {
    let cells = grids[0].len();
    if cells < 4096 {
        return (0..cells)
            .map(|cell| shallow_shear_cell(grids, cell))
            .collect();
    }
    let mut out = vec![0.0_f32; cells];
    out.par_chunks_mut(4096)
        .enumerate()
        .for_each(|(chunk_idx, dst)| {
            let base = chunk_idx * 4096;
            for (offset, slot) in dst.iter_mut().enumerate() {
                *slot = shallow_shear_cell(grids, base + offset);
            }
        });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shear_inputs_keep_logical_order_and_exact_missing_values() {
        use numpy::ndarray::{arr0, array, s};

        let missing = f32::from_bits(0x7fc0_1234);
        let field = array![[1.0_f32, -0.0, missing], [4.0, 5.0, 6.0]];
        for view in [
            field.view(),
            field.t(),
            field.slice(s![..;-1, ..]),
            field.slice(s![.., ..;-2]),
            field.slice(s![..0, ..]),
        ] {
            let values = copy_shear_grid(view.view().into_dyn());
            assert!(values
                .iter()
                .map(|v| v.to_bits())
                .eq(view.iter().map(|v| v.to_bits())));
        }
        assert_eq!(copy_shear_grid(arr0(3.0).view().into_dyn()), [3.0]);
    }

    #[test]
    fn shallow_shear_brackets_the_actual_terrain_and_preserves_missing_data() {
        let mut grids = vec![vec![0.0, 1500.0, 0.0, f32::NAN], vec![0.0; 4], vec![0.0; 4]];
        for height in [500.0, 1000.0, 2000.0, 3000.0, 4000.0, 5000.0] {
            grids.extend([vec![height; 4], vec![height / 100.0; 4], vec![0.0; 4]]);
        }
        grids[1][2] = f32::NAN;
        let values = shallow_shear(&grids);
        assert!((values[0] - 19.438445).abs() < 1e-5);
        assert!((values[1] - 48.59611).abs() < 1e-5);
        assert!(values[2].is_nan() && values[3].is_nan());

        // Multi-chunk (>= 4,096 cells) parallel parity including +/-Infinity and NaN surfaces.
        let cells = 9_991;
        let mut big = Vec::with_capacity(21);
        big.push(
            (0..cells)
                .map(|i| match i % 13 {
                    0 => f32::NAN,
                    1 => f32::INFINITY,
                    2 => f32::NEG_INFINITY,
                    _ => ((i * 37) % 2200) as f32,
                })
                .collect(),
        );
        big.push((0..cells).map(|i| ((i % 17) as f32) - 8.0).collect());
        big.push(
            (0..cells)
                .map(|i| {
                    if i % 29 == 0 {
                        f32::NAN
                    } else {
                        (i % 11) as f32
                    }
                })
                .collect(),
        );
        for (lvl, height) in [500.0_f32, 1000.0, 2000.0, 3000.0, 4000.0, 5000.0]
            .into_iter()
            .enumerate()
        {
            big.push((0..cells).map(|i| height + (i % 90) as f32).collect());
            big.push(
                (0..cells)
                    .map(|i| (lvl as f32) * 4.0 + (i % 7) as f32)
                    .collect(),
            );
            big.push(
                (0..cells)
                    .map(|i| (lvl as f32) * 3.0 - (i % 5) as f32)
                    .collect(),
            );
        }
        let got = shallow_shear(&big);
        for cell in 0..cells {
            let (surface, u, v) = (big[0][cell], big[1][cell], big[2][cell]);
            let target = surface + 1000.0;
            let mut lower = (surface + 10.0, u, v);
            let mut exp = f32::NAN;
            for level in 0..SHEAR_LEVELS.len() {
                let base = 3 + level * 3;
                let upper = (big[base][cell], big[base + 1][cell], big[base + 2][cell]);
                if !upper.0.is_finite() || upper.0 <= surface + 10.0 {
                    continue;
                }
                if lower.0 <= target && target <= upper.0 && upper.0 > lower.0 {
                    let weight = (target - lower.0) / (upper.0 - lower.0);
                    exp = ((lower.1 + weight * (upper.1 - lower.1) - u)
                        .hypot(lower.2 + weight * (upper.2 - lower.2) - v))
                        * 1.9438445;
                    break;
                }
                lower = upper;
            }
            assert_eq!(got[cell].to_bits(), exp.to_bits(), "cell {cell}");
        }
    }

    #[test]
    fn shallow_shear_skips_missing_pressure_level_height_without_poisoning_bracket() {
        let mut grids = vec![vec![200.0_f32], vec![0.0_f32], vec![0.0_f32]];
        let levels = [
            (f32::NAN, f32::NAN, f32::NAN), // 925 mb masked
            (1500.0, 10.0, 0.0),            // 850 mb brackets 1 km AGL (1200 m)
            (2500.0, 15.0, 0.0),
            (3500.0, 20.0, 0.0),
            (4500.0, 25.0, 0.0),
            (5500.0, 30.0, 0.0),
        ];
        for (h, u, v) in levels {
            grids.extend([vec![h], vec![u], vec![v]]);
        }
        let got = shallow_shear(&grids)[0];
        let expected = ((1200.0_f32 - 210.0) / (1500.0 - 210.0)) * 10.0 * 1.9438445;
        assert!(
            (got - expected).abs() < 1e-4,
            "got {got}, expected {expected}"
        );
    }
}
