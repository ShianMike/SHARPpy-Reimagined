//! NumPy layout and broadcasting boundary shared by native field calculations.

use numpy::{
    ndarray::{ArrayD, ArrayViewD, IxDyn},
    AllowTypeChange, IntoPyArray, PyArrayLike0, PyArrayLikeDyn, PyReadonlyArrayDyn,
    PyUntypedArrayMethods, TypeMustMatch,
};
use pyo3::{exceptions::PyValueError, prelude::*};

#[derive(FromPyObject)]
pub(crate) enum NumericGrid<'py> {
    #[pyo3(transparent)]
    Single(PyReadonlyArrayDyn<'py, f32>),
    #[pyo3(transparent)]
    SingleScalar(PyArrayLike0<'py, f32, TypeMustMatch>),
    #[pyo3(transparent)]
    Double(PyArrayLikeDyn<'py, f64, AllowTypeChange>),
}

pub(crate) enum Buffer {
    Single(Vec<f32>),
    Double(Vec<f64>),
}

impl Buffer {
    pub fn value(&self, index: usize) -> f64 {
        match self {
            Self::Single(values) => f64::from(values[if values.len() == 1 { 0 } else { index }]),
            Self::Double(values) => values[if values.len() == 1 { 0 } else { index }],
        }
    }
    pub fn single(&self) -> bool {
        matches!(self, Self::Single(_))
    }
}

pub(crate) struct Grids {
    pub shape: Vec<usize>,
    pub buffers: Vec<Buffer>,
    pub cells: usize,
}

fn materialize<T: Copy>(values: ArrayViewD<'_, T>) -> Vec<T> {
    if let Some(slice) = values.as_slice() {
        return slice.to_vec();
    }
    // Walk logical rows even when the outer axes are strided. Broadcasting
    // can repeat an entire row or a single value along the innermost axis.
    let mut out = Vec::with_capacity(values.len());
    for row in values.rows() {
        if row.strides()[0] == 0 && !row.is_empty() {
            out.resize(out.len() + row.len(), row[0]);
        } else if let Some(slice) = row.as_slice() {
            out.extend_from_slice(slice);
        } else {
            out.extend(row.iter().copied());
        }
    }
    out
}

fn expand<T: Copy>(shape: &[usize], dimensions: &[usize], values: Vec<T>) -> Vec<T> {
    if dimensions == shape || values.len() == 1 {
        values
    } else {
        let source =
            ArrayD::from_shape_vec(IxDyn(dimensions), values).expect("validated NumPy dimensions");
        let view = source
            .broadcast(IxDyn(shape))
            .expect("validated broadcast dimensions");
        materialize(view)
    }
}

pub(crate) fn broadcast(inputs: Vec<NumericGrid<'_>>) -> PyResult<Grids> {
    let mut shape = Vec::new();
    let mut arrays = Vec::with_capacity(inputs.len());
    for input in inputs {
        let (dimensions, buffer) = match input {
            NumericGrid::Single(array) => (
                array.shape().to_vec(),
                Buffer::Single(materialize(array.as_array())),
            ),
            NumericGrid::SingleScalar(array) => (
                Vec::new(),
                Buffer::Single(materialize(array.as_array().into_dyn())),
            ),
            NumericGrid::Double(array) => (
                array.shape().to_vec(),
                Buffer::Double(materialize(array.as_array())),
            ),
        };
        shape = common_shape(&shape, &dimensions).map_err(PyValueError::new_err)?;
        arrays.push((dimensions, buffer));
    }
    let cells = shape
        .iter()
        .try_fold(1usize, |count, &n| count.checked_mul(n))
        .ok_or_else(|| PyValueError::new_err("broadcast grid dimensions overflow"))?;
    let buffers = arrays
        .into_iter()
        .map(|(dimensions, buffer)| match buffer {
            Buffer::Single(values) => Buffer::Single(expand(&shape, &dimensions, values)),
            Buffer::Double(values) => Buffer::Double(expand(&shape, &dimensions, values)),
        })
        .collect();
    Ok(Grids {
        shape,
        buffers,
        cells,
    })
}

/// Own a two-dimensional map in logical row order before releasing the GIL.
/// A transposed array may be contiguous in memory but not in row order.
pub(crate) fn copy_grid_rows<T: Copy>(values: numpy::ndarray::ArrayView2<'_, T>) -> Vec<T> {
    match values.as_slice() {
        Some(cells) => cells.to_vec(),
        None => values.iter().copied().collect(),
    }
}

fn common_shape(left: &[usize], right: &[usize]) -> Result<Vec<usize>, &'static str> {
    let rank = left.len().max(right.len());
    let mut output = vec![1; rank];
    for (shape, offset) in [(left, rank - left.len()), (right, rank - right.len())] {
        for (index, &size) in shape.iter().enumerate() {
            let slot = &mut output[offset + index];
            if *slot == 1 {
                *slot = size;
            } else if size != 1 && *slot != size {
                return Err("field arrays cannot be broadcast together");
            }
        }
    }
    Ok(output)
}

pub(crate) fn output(py: Python<'_>, shape: &[usize], values: Vec<f64>, single: bool) -> Py<PyAny> {
    if single {
        ArrayD::from_shape_vec(IxDyn(shape), values.into_iter().map(|v| v as f32).collect())
            .expect("preserved field dimensions")
            .into_pyarray(py)
            .into_any()
            .unbind()
    } else {
        ArrayD::from_shape_vec(IxDyn(shape), values)
            .expect("preserved field dimensions")
            .into_pyarray(py)
            .into_any()
            .unbind()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use numpy::ndarray::{array, s, Array2, ShapeBuilder};

    #[test]
    fn fortran_transposed_and_negative_stride_inputs_keep_logical_cell_order() {
        let grid = array![[1.0f32, 2.0, 3.0], [4.0, 5.0, 6.0]];
        let fortran =
            Array2::from_shape_vec((2, 3).f(), vec![1.0f64, 4.0, 2.0, 5.0, 3.0, 6.0]).unwrap();
        assert_eq!(
            materialize(grid.view().into_dyn()),
            [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]
        );
        assert_eq!(
            materialize(fortran.view().into_dyn()),
            [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]
        );
        assert_eq!(
            materialize(grid.t().into_dyn()),
            [1.0, 4.0, 2.0, 5.0, 3.0, 6.0]
        );
        assert_eq!(
            materialize(grid.slice(s![..,..;-1]).into_dyn()),
            [3.0, 2.0, 1.0, 6.0, 5.0, 4.0]
        );
    }
    #[test]
    fn broadcast_copies_rows_and_repeated_columns_without_changing_bits() {
        let source = [-0.0_f64, f64::from_bits(0x7ff8_0000_0000_003a), 2.0];
        let bits = source.map(f64::to_bits);
        let rows = expand(&[2, 3], &[3], source.to_vec());
        assert!(rows.iter().map(|v| v.to_bits()).eq(bits.repeat(2)));

        let planes = expand(&[2, 3, 4], &[3, 1], source.to_vec());
        let expected = bits.repeat(2).into_iter().flat_map(|v| [v; 4]);
        assert!(planes.iter().map(|v| v.to_bits()).eq(expected));
        assert!(expand(&[2, 0], &[2, 1], vec![1.0, 2.0]).is_empty());
    }

    #[test]
    fn map_grid_copies_preserve_bits_in_logical_order() {
        let grid = array![
            [0.0f32, -0.0, 2.0],
            [f32::from_bits(0x7fc00001), 4.0, f32::INFINITY]
        ];
        for view in [
            grid.view(),
            grid.t(),
            grid.slice(s![..;-1, ..]),
            grid.slice(s![.., ..;-2]),
            grid.slice(s![..0, ..]),
            grid.slice(s![..1, ..]).broadcast((4, 3)).unwrap(),
        ] {
            let actual = copy_grid_rows(view);
            assert!(actual
                .into_iter()
                .map(f32::to_bits)
                .eq(view.iter().copied().map(f32::to_bits)));
        }
        let fortran = Array2::from_shape_vec((2, 2).f(), vec![1.0f64, 3., 2., 4.]).unwrap();
        assert_eq!(copy_grid_rows(fortran.view()), [1., 2., 3., 4.]);
    }

    #[test]
    fn broadcasting_preserves_axes_scalars_empty_grids_and_rejects_conflicts() {
        assert_eq!(common_shape(&[2, 1], &[3]).unwrap(), [2, 3]);
        assert_eq!(common_shape(&[], &[2, 3]).unwrap(), [2, 3]);
        assert_eq!(common_shape(&[0, 3], &[1, 3]).unwrap(), [0, 3]);
        assert!(common_shape(&[2, 3], &[4]).is_err());
        assert_eq!(common_shape(&[], &[]).unwrap(), Vec::<usize>::new());
    }
}
