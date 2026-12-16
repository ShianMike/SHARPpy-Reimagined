//! Validate NumPy layouts once and detach owned, bounded interpolation batches.

use numpy::{
    ndarray::{ArrayD, ArrayViewD, IxDyn},
    AllowTypeChange, IntoPyArray, PyArrayDyn, PyArrayLikeDyn, PyReadonlyArrayDyn,
    PyUntypedArrayMethods,
};
use pyo3::{
    exceptions::{PyMemoryError, PyValueError},
    prelude::*,
};
use std::borrow::Cow;

fn try_vec_with_capacity<T>(cap: usize) -> PyResult<Vec<T>> {
    let mut vec = Vec::new();
    vec.try_reserve_exact(cap).map_err(|err| {
        PyMemoryError::new_err(format!("height-grid buffer allocation failed: {err}"))
    })?;
    Ok(vec)
}

#[derive(FromPyObject)]
enum Grid<'py> {
    #[pyo3(transparent)]
    Single(PyReadonlyArrayDyn<'py, f32>),
    #[pyo3(transparent)]
    Double(PyArrayLikeDyn<'py, f64, AllowTypeChange>),
}

enum Buffer<'a> {
    Single(Cow<'a, [f32]>),
    Double(Cow<'a, [f64]>),
}

fn logical_values<T: Copy>(array: ArrayViewD<'_, T>) -> PyResult<Cow<'_, [T]>> {
    match array.to_slice() {
        Some(values) => Ok(Cow::Borrowed(values)),
        None => {
            let mut values = try_vec_with_capacity::<T>(array.len())?;
            values.extend(array.iter().copied());
            Ok(Cow::Owned(values))
        }
    }
}

impl<'py> Grid<'py> {
    fn shape(&self) -> &[usize] {
        match self {
            Self::Single(array) => array.shape(),
            Self::Double(array) => array.shape(),
        }
    }

    fn buffer(&self) -> PyResult<Buffer<'_>> {
        match self {
            Self::Single(array) => Ok(Buffer::Single(logical_values(array.as_array())?)),
            Self::Double(array) => Ok(Buffer::Double(logical_values(array.as_array())?)),
        }
    }
}

impl Buffer<'_> {
    fn append_f32(&self, first: usize, end: usize, output: &mut Vec<f32>) {
        match self {
            Self::Single(values) => output.extend_from_slice(&values[first..end]),
            Self::Double(_) => unreachable!("append_f32 only called on Single buffers"),
        }
    }

    fn append_f64(&self, first: usize, end: usize, output: &mut Vec<f64>) {
        match self {
            Self::Single(values) => {
                output.extend(values[first..end].iter().map(|&value| value as f64))
            }
            Self::Double(values) => output.extend_from_slice(&values[first..end]),
        }
    }
}

const BATCH_CELLS: usize = 131_072;

#[pyfunction(signature=(heights, values, target, missing=f64::NAN))]
fn interpolate_height_grid<'py>(
    py: Python<'py>,
    heights: Vec<Grid<'py>>,
    values: Vec<Grid<'py>>,
    target: Grid<'py>,
    missing: f64,
) -> PyResult<Bound<'py, PyArrayDyn<f64>>> {
    let output_shape = target.shape().to_vec();
    if heights.len() != values.len()
        || heights
            .iter()
            .chain(&values)
            .any(|grid| grid.shape() != output_shape)
    {
        return Err(PyValueError::new_err(
            "height/value layers and target grid do not match",
        ));
    }
    let levels = heights.len();
    let cells = output_shape
        .iter()
        .try_fold(1usize, |acc, &dim| acc.checked_mul(dim))
        .ok_or_else(|| PyValueError::new_err("height-grid output shape overflows"))?;
    let mut output = try_vec_with_capacity::<f64>(cells)?;
    if levels < 2 || cells == 0 {
        output.resize(cells, (missing as f32) as f64);
        let output = ArrayD::from_shape_vec(IxDyn(&output_shape), output)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        return Ok(output.into_pyarray(py));
    }
    output.resize(cells, 0.0_f64);
    let heights = heights
        .iter()
        .map(Grid::buffer)
        .collect::<PyResult<Vec<_>>>()?;
    let values = values
        .iter()
        .map(Grid::buffer)
        .collect::<PyResult<Vec<_>>>()?;
    let target = target.buffer()?;
    let precision = crate::height_grid::Precision {
        heights_f32: heights.iter().all(|grid| matches!(grid, Buffer::Single(_))),
        values_f32: values.iter().all(|grid| matches!(grid, Buffer::Single(_))),
        target_f32: matches!(target, Buffer::Single(_)),
    };
    let batch_cap = cells.min(BATCH_CELLS);
    let batch_elems = batch_cap
        .checked_mul(levels)
        .ok_or_else(|| PyValueError::new_err("height-grid batch size overflows"))?;
    if precision.heights_f32 && precision.values_f32 {
        let mut height_batch = try_vec_with_capacity::<f32>(batch_elems)?;
        let mut value_batch = try_vec_with_capacity::<f32>(batch_elems)?;
        let mut target_f32 =
            try_vec_with_capacity::<f32>(if precision.target_f32 { batch_cap } else { 0 })?;
        let mut target_f64 =
            try_vec_with_capacity::<f64>(if precision.target_f32 { 0 } else { batch_cap })?;
        for (first, out_chunk) in (0..cells)
            .step_by(BATCH_CELLS)
            .zip(output.chunks_mut(BATCH_CELLS))
        {
            let end = first + out_chunk.len();
            height_batch.clear();
            value_batch.clear();
            for (height, value) in heights.iter().zip(&values) {
                height.append_f32(first, end, &mut height_batch);
                value.append_f32(first, end, &mut value_batch);
            }
            if precision.target_f32 {
                target_f32.clear();
                target.append_f32(first, end, &mut target_f32);
                let (hb, vb, tb) = (&height_batch, &value_batch, &target_f32);
                py.detach(move || {
                    crate::height_grid::interpolate_f32_into(
                        hb,
                        vb,
                        crate::height_grid::TargetSlice::Single(tb),
                        levels,
                        missing,
                        out_chunk,
                    );
                });
            } else {
                target_f64.clear();
                target.append_f64(first, end, &mut target_f64);
                let (hb, vb, tb) = (&height_batch, &value_batch, &target_f64);
                py.detach(move || {
                    crate::height_grid::interpolate_f32_into(
                        hb,
                        vb,
                        crate::height_grid::TargetSlice::Double(tb),
                        levels,
                        missing,
                        out_chunk,
                    );
                });
            }
        }
    } else {
        let mut height_batch = try_vec_with_capacity::<f64>(batch_elems)?;
        let mut value_batch = try_vec_with_capacity::<f64>(batch_elems)?;
        let mut target_batch = try_vec_with_capacity::<f64>(batch_cap)?;
        for (first, out_chunk) in (0..cells)
            .step_by(BATCH_CELLS)
            .zip(output.chunks_mut(BATCH_CELLS))
        {
            let end = first + out_chunk.len();
            height_batch.clear();
            value_batch.clear();
            target_batch.clear();
            for (height, value) in heights.iter().zip(&values) {
                height.append_f64(first, end, &mut height_batch);
                value.append_f64(first, end, &mut value_batch);
            }
            target.append_f64(first, end, &mut target_batch);
            let (hb, vb, tb) = (&height_batch, &value_batch, &target_batch);
            py.detach(move || {
                crate::height_grid::interpolate_into(
                    hb, vb, tb, levels, precision, missing, out_chunk,
                );
            });
        }
    }
    let output = ArrayD::from_shape_vec(IxDyn(&output_shape), output)
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    Ok(output.into_pyarray(py))
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(interpolate_height_grid, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use numpy::ndarray::{array, s, Array2, ShapeBuilder};

    #[test]
    fn c_fortran_transposed_and_strided_grids_keep_logical_cell_order() {
        let c = array![[1_f32, 2., 3.], [4., 5., 6.]];
        assert!(matches!(
            logical_values(c.view().into_dyn()).unwrap(),
            Cow::Borrowed(_)
        ));
        let fortran = Array2::from_shape_vec((2, 3).f(), vec![1_f32, 4., 2., 5., 3., 6.]).unwrap();
        assert_eq!(
            logical_values(fortran.view().into_dyn()).unwrap().as_ref(),
            &[1., 2., 3., 4., 5., 6.]
        );
        assert_eq!(
            logical_values(c.t().into_dyn()).unwrap().as_ref(),
            &[1., 4., 2., 5., 3., 6.]
        );
        assert_eq!(
            logical_values(c.slice(s![.., ..;-1]).into_dyn())
                .unwrap()
                .as_ref(),
            &[3., 2., 1., 6., 5., 4.]
        );
        let double = fortran.mapv(f64::from);
        assert_eq!(
            logical_values(double.view().into_dyn()).unwrap().as_ref(),
            &[1., 2., 3., 4., 5., 6.]
        );
    }

    #[test]
    fn bindings_cover_native_f32_mixed_precision_short_levels_and_chunk_reuse() {
        use numpy::PyArrayMethods;
        Python::initialize();
        Python::attach(|py| {
            let cells = BATCH_CELLS + 7;
            let mut h0_f32 = ArrayD::from_elem(IxDyn(&[cells]), 0.0_f32);
            let mut h1_f32 = ArrayD::from_elem(IxDyn(&[cells]), 3.0_f32);
            let mut v0_f32 = ArrayD::from_elem(IxDyn(&[cells]), 20.0_f32);
            let mut v1_f32 = ArrayD::from_elem(IxDyn(&[cells]), 10.0_f32);
            let mut t_f32 = ArrayD::from_elem(IxDyn(&[cells]), 1.0_f32);
            let mut t_f64 = ArrayD::from_elem(IxDyn(&[cells]), 1.0_f64);

            for offset in 0..7 {
                let idx = BATCH_CELLS + offset;
                h0_f32[idx] = 1.0;
                h1_f32[idx] = 4.0;
                v0_f32[idx] = 50.0 + offset as f32;
                v1_f32[idx] = 13.0;
                t_f32[idx] = 2.0;
                t_f64[idx] = 2.0;
            }

            // Native f32 + f32 target across 2 chunks
            let out_f32 = interpolate_height_grid(
                py,
                vec![
                    Grid::Single(h0_f32.clone().into_pyarray(py).readonly()),
                    Grid::Single(h1_f32.clone().into_pyarray(py).readonly()),
                ],
                vec![
                    Grid::Single(v0_f32.clone().into_pyarray(py).readonly()),
                    Grid::Single(v1_f32.clone().into_pyarray(py).readonly()),
                ],
                Grid::Single(t_f32.clone().into_pyarray(py).readonly()),
                -9999.0,
            )
            .unwrap();
            let want_f32_b1 = 20.0 + f64::from(-10.0_f32) * f64::from(1.0_f32 / 3.0_f32);
            let want_f32_b2_first =
                50.0 + f64::from(13.0_f32 - 50.0_f32) * f64::from(1.0_f32 / 3.0_f32);
            let want_f32_b2_last =
                56.0 + f64::from(13.0_f32 - 56.0_f32) * f64::from(1.0_f32 / 3.0_f32);
            let out_f32_slice = out_f32.readonly();
            let out_f32_slice = out_f32_slice.as_slice().unwrap();
            assert_eq!(out_f32_slice[0].to_bits(), want_f32_b1.to_bits());
            assert_eq!(
                out_f32_slice[BATCH_CELLS - 1].to_bits(),
                want_f32_b1.to_bits()
            );
            assert_eq!(
                out_f32_slice[BATCH_CELLS].to_bits(),
                want_f32_b2_first.to_bits()
            );
            assert_eq!(
                out_f32_slice[cells - 1].to_bits(),
                want_f32_b2_last.to_bits()
            );

            // Native f32 + f64 target across 2 chunks
            let out_mixed = interpolate_height_grid(
                py,
                vec![
                    Grid::Single(h0_f32.clone().into_pyarray(py).readonly()),
                    Grid::Single(h1_f32.clone().into_pyarray(py).readonly()),
                ],
                vec![
                    Grid::Single(v0_f32.clone().into_pyarray(py).readonly()),
                    Grid::Single(v1_f32.clone().into_pyarray(py).readonly()),
                ],
                Grid::Double(t_f64.clone().into_pyarray(py).extract().unwrap()),
                -9999.0,
            )
            .unwrap();
            let want_mixed_b1: f64 = 20.0 + (-10.0) * (1.0_f64 / 3.0_f64);
            let want_mixed_b2_first: f64 = 50.0 + (-37.0) * (1.0_f64 / 3.0_f64);
            let want_mixed_b2_last: f64 = 56.0 + (-43.0) * (1.0_f64 / 3.0_f64);
            let out_mixed_slice = out_mixed.readonly();
            let out_mixed_slice = out_mixed_slice.as_slice().unwrap();
            assert_eq!(out_mixed_slice[0].to_bits(), want_mixed_b1.to_bits());
            assert_eq!(
                out_mixed_slice[BATCH_CELLS - 1].to_bits(),
                want_mixed_b1.to_bits()
            );
            assert_eq!(
                out_mixed_slice[BATCH_CELLS].to_bits(),
                want_mixed_b2_first.to_bits()
            );
            assert_eq!(
                out_mixed_slice[cells - 1].to_bits(),
                want_mixed_b2_last.to_bits()
            );

            // Genuine f64 layers across 2 chunks
            let eps = f64::exp2(-30.0);
            let h0_f64 = ArrayD::from_elem(IxDyn(&[cells]), 0.0_f64);
            let h1_f64 = ArrayD::from_elem(IxDyn(&[cells]), 2.0_f64);
            let v0_f64 = ArrayD::from_elem(IxDyn(&[cells]), 0.0_f64);
            let mut v1_f64 = ArrayD::from_elem(IxDyn(&[cells]), 1.0_f64 + eps);
            let t_mid_f64 = ArrayD::from_elem(IxDyn(&[cells]), 1.0_f64);
            for offset in 0..7 {
                v1_f64[BATCH_CELLS + offset] = 3.0_f64 + (offset as f64 + 1.0) * eps;
            }
            let out_f64 = interpolate_height_grid(
                py,
                vec![
                    Grid::Double(h0_f64.into_pyarray(py).extract().unwrap()),
                    Grid::Double(h1_f64.into_pyarray(py).extract().unwrap()),
                ],
                vec![
                    Grid::Double(v0_f64.into_pyarray(py).extract().unwrap()),
                    Grid::Double(v1_f64.into_pyarray(py).extract().unwrap()),
                ],
                Grid::Double(t_mid_f64.into_pyarray(py).extract().unwrap()),
                -9999.0,
            )
            .unwrap();
            let out_f64_slice = out_f64.readonly();
            let out_f64_slice = out_f64_slice.as_slice().unwrap();
            let want_f64_b1 = 0.5 + f64::exp2(-31.0);
            let want_f64_b2_first = 1.5 + f64::exp2(-31.0);
            let want_f64_b2_last = 1.5 + 7.0 * f64::exp2(-31.0);
            assert_eq!(out_f64_slice[0].to_bits(), want_f64_b1.to_bits());
            assert_eq!(
                out_f64_slice[BATCH_CELLS - 1].to_bits(),
                want_f64_b1.to_bits()
            );
            assert_eq!(
                out_f64_slice[BATCH_CELLS].to_bits(),
                want_f64_b2_first.to_bits()
            );
            assert_eq!(
                out_f64_slice[cells - 1].to_bits(),
                want_f64_b2_last.to_bits()
            );

            // levels < 2 fast path
            let out_short = interpolate_height_grid(
                py,
                vec![Grid::Single(h0_f32.into_pyarray(py).readonly())],
                vec![Grid::Single(v0_f32.into_pyarray(py).readonly())],
                Grid::Single(t_f32.into_pyarray(py).readonly()),
                -9999.0,
            )
            .unwrap();
            assert!(out_short
                .readonly()
                .as_slice()
                .unwrap()
                .iter()
                .all(|&v| v == -9999.0));
        });
    }
}
