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

#[derive(Clone, Copy)]
pub(crate) enum BufferView<'a> {
    Single(&'a [f32]),
    Double(&'a [f64]),
}

impl<'a> BufferView<'a> {
    #[inline]
    pub fn len(self) -> usize {
        match self {
            Self::Single(values) => values.len(),
            Self::Double(values) => values.len(),
        }
    }

    #[inline]
    pub fn single(self) -> bool {
        matches!(self, Self::Single(_))
    }

    #[inline]
    pub fn byte_range(self) -> (*const u8, usize) {
        match self {
            Self::Single(values) => (values.as_ptr().cast(), std::mem::size_of_val(values)),
            Self::Double(values) => (values.as_ptr().cast(), std::mem::size_of_val(values)),
        }
    }

    #[inline]
    pub fn value(self, index: usize) -> f64 {
        match self {
            Self::Single(values) => f64::from(values[if values.len() == 1 { 0 } else { index }]),
            Self::Double(values) => values[if values.len() == 1 { 0 } else { index }],
        }
    }
}

pub(crate) enum Buffer {
    Single(Vec<f32>),
    Double(Vec<f64>),
}

impl Buffer {
    #[inline]
    pub fn as_view(&self) -> BufferView<'_> {
        match self {
            Self::Single(values) => BufferView::Single(values),
            Self::Double(values) => BufferView::Double(values),
        }
    }

    #[inline]
    pub fn value(&self, index: usize) -> f64 {
        self.as_view().value(index)
    }

    pub fn single(&self) -> bool {
        matches!(self, Self::Single(_))
    }
}

pub(crate) enum OwnedOrBorrowed<'a> {
    Borrowed(BufferView<'a>),
    Owned(Buffer),
}

impl<'a> OwnedOrBorrowed<'a> {
    #[inline]
    pub fn as_view(&self) -> BufferView<'_> {
        match self {
            Self::Borrowed(view) => *view,
            Self::Owned(buffer) => buffer.as_view(),
        }
    }

    #[inline]
    pub fn into_owned(self) -> Buffer {
        match self {
            Self::Borrowed(BufferView::Single(values)) => Buffer::Single(values.to_vec()),
            Self::Borrowed(BufferView::Double(values)) => Buffer::Double(values.to_vec()),
            Self::Owned(buffer) => buffer,
        }
    }
}

pub(crate) struct GridViews<'a> {
    pub shape: Vec<usize>,
    pub buffers: Vec<OwnedOrBorrowed<'a>>,
    pub cells: usize,
}

impl<'a> GridViews<'a> {
    #[inline]
    pub fn all_owned(&self) -> bool {
        self.buffers
            .iter()
            .all(|entry| matches!(entry, OwnedOrBorrowed::Owned(_)))
    }

    /// Move already-materialized buffers without copying, snapshotting only borrowed slices.
    pub fn into_owned(self) -> Grids {
        Grids {
            shape: self.shape,
            buffers: self
                .buffers
                .into_iter()
                .map(OwnedOrBorrowed::into_owned)
                .collect(),
            cells: self.cells,
        }
    }
}

pub(crate) enum OutputBuffer {
    Single(Vec<f32>),
    Double(Vec<f64>),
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

/// Borrow contiguous matching/scalar NumPy arrays zero-copy while holding the GIL,
/// falling back to owned materialization only for strided or non-scalar broadcast inputs.
pub(crate) fn broadcast_views<'a>(inputs: &'a [NumericGrid<'_>]) -> PyResult<GridViews<'a>> {
    let mut shape = Vec::new();
    for input in inputs {
        let dims: &[usize] = match input {
            NumericGrid::Single(array) => array.shape(),
            NumericGrid::SingleScalar(_) => &[],
            NumericGrid::Double(array) => array.shape(),
        };
        shape = common_shape(&shape, dims).map_err(PyValueError::new_err)?;
    }
    let cells = shape
        .iter()
        .try_fold(1usize, |count, &n| count.checked_mul(n))
        .ok_or_else(|| PyValueError::new_err("broadcast grid dimensions overflow"))?;
    let mut buffers = Vec::with_capacity(inputs.len());
    for input in inputs {
        let entry = match input {
            NumericGrid::Single(array) => {
                let dims = array.shape();
                let view = array.as_array();
                if (dims == shape.as_slice() && view.is_standard_layout()) || view.len() == 1 {
                    if let Ok(slice) = array.as_slice() {
                        OwnedOrBorrowed::Borrowed(BufferView::Single(slice))
                    } else {
                        OwnedOrBorrowed::Owned(Buffer::Single(expand(
                            &shape,
                            dims,
                            materialize(view),
                        )))
                    }
                } else {
                    OwnedOrBorrowed::Owned(Buffer::Single(expand(&shape, dims, materialize(view))))
                }
            }
            NumericGrid::SingleScalar(array) => {
                if let Ok(slice) = array.as_slice() {
                    OwnedOrBorrowed::Borrowed(BufferView::Single(slice))
                } else {
                    OwnedOrBorrowed::Owned(Buffer::Single(materialize(array.as_array().into_dyn())))
                }
            }
            NumericGrid::Double(array) => {
                let dims = array.shape();
                let view = array.as_array();
                if (dims == shape.as_slice() && view.is_standard_layout()) || view.len() == 1 {
                    if let Ok(slice) = array.as_slice() {
                        OwnedOrBorrowed::Borrowed(BufferView::Double(slice))
                    } else {
                        OwnedOrBorrowed::Owned(Buffer::Double(expand(
                            &shape,
                            dims,
                            materialize(view),
                        )))
                    }
                } else {
                    OwnedOrBorrowed::Owned(Buffer::Double(expand(&shape, dims, materialize(view))))
                }
            }
        };
        buffers.push(entry);
    }
    Ok(GridViews {
        shape,
        buffers,
        cells,
    })
}

pub(crate) fn output_buffer(py: Python<'_>, shape: &[usize], values: OutputBuffer) -> Py<PyAny> {
    match values {
        OutputBuffer::Single(values) => ArrayD::from_shape_vec(IxDyn(shape), values)
            .expect("preserved field dimensions")
            .into_pyarray(py)
            .into_any()
            .unbind(),
        OutputBuffer::Double(values) => ArrayD::from_shape_vec(IxDyn(shape), values)
            .expect("preserved field dimensions")
            .into_pyarray(py)
            .into_any()
            .unbind(),
    }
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

    #[test]
    fn broadcast_views_borrows_c_contiguous_and_materializes_fortran_or_transposed() {
        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| {
            let c_f32 = array![[1.0f32, 2.0, 3.0], [4.0, 5.0, 6.0]]
                .into_dyn()
                .into_pyarray(py);
            let f_f32 = Array2::from_shape_vec((2, 3).f(), vec![1.0f32, 4.0, 2.0, 5.0, 3.0, 6.0])
                .unwrap()
                .into_dyn()
                .into_pyarray(py);
            let f_f64 = Array2::from_shape_vec((2, 3).f(), vec![1.0f64, 4.0, 2.0, 5.0, 3.0, 6.0])
                .unwrap()
                .into_dyn()
                .into_pyarray(py);
            let scalar_f32 = Array2::from_elem((1, 1), 10.0f32)
                .into_dyn()
                .into_pyarray(py);

            let inputs = [
                c_f32.extract::<NumericGrid<'_>>().unwrap(),
                f_f32.extract::<NumericGrid<'_>>().unwrap(),
                f_f64.extract::<NumericGrid<'_>>().unwrap(),
                scalar_f32.extract::<NumericGrid<'_>>().unwrap(),
            ];
            let views = broadcast_views(&inputs).unwrap();
            assert_eq!(views.shape, [2, 3]);
            assert_eq!(views.cells, 6);
            // C-contiguous and 1-element scalar are borrowed zero-copy; Fortran views are materialized in row order.
            assert!(matches!(views.buffers[0], OwnedOrBorrowed::Borrowed(_)));
            assert!(matches!(views.buffers[1], OwnedOrBorrowed::Owned(_)));
            assert!(matches!(views.buffers[2], OwnedOrBorrowed::Owned(_)));
            assert!(matches!(views.buffers[3], OwnedOrBorrowed::Borrowed(_)));

            for idx in 0..6 {
                let expected = (idx + 1) as f64;
                assert_eq!(views.buffers[0].as_view().value(idx), expected);
                assert_eq!(views.buffers[1].as_view().value(idx), expected);
                assert_eq!(views.buffers[2].as_view().value(idx), expected);
                assert_eq!(views.buffers[3].as_view().value(idx), 10.0);
            }

            let owned_f32_ptr = match &views.buffers[1] {
                OwnedOrBorrowed::Owned(Buffer::Single(values)) => values.as_ptr(),
                _ => panic!("expected materialized Single buffer"),
            };
            let owned = views.into_owned();
            assert!(matches!(
                &owned.buffers[1],
                Buffer::Single(values) if values.as_ptr() == owned_f32_ptr
            ));
            assert!(matches!(
                &owned.buffers[3],
                Buffer::Single(values) if values.len() == 1 && values[0] == 10.0
            ));
            for idx in 0..6 {
                let expected = (idx + 1) as f64;
                assert_eq!(owned.buffers[0].value(idx), expected);
                assert_eq!(owned.buffers[1].value(idx), expected);
                assert_eq!(owned.buffers[2].value(idx), expected);
                assert_eq!(owned.buffers[3].value(idx), 10.0);
            }
        });
    }
}
