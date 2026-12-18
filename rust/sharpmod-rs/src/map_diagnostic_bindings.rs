//! Convert and broadcast field buffers once before native diagnostic evaluation.

use crate::{
    map_diagnostics::{evaluate_views, Diagnostic},
    numeric_grid::{self, NumericGrid},
};
use pyo3::{exceptions::PyValueError, prelude::*};

#[pyfunction]
pub(crate) fn derive_map_diagnostic(
    py: Python<'_>,
    diagnostic: &str,
    values: Vec<NumericGrid<'_>>,
) -> PyResult<Py<PyAny>> {
    let kind = Diagnostic::parse(diagnostic).map_err(PyValueError::new_err)?;
    if values.len() != kind.arity() {
        return Err(PyValueError::new_err(
            "incorrect map diagnostic input count",
        ));
    }
    let precipitation = matches!(kind, Diagnostic::PrecipitationType);
    let owned = numeric_grid::broadcast_views(&values)?.into_owned();
    drop(values);
    let single = if precipitation {
        owned.buffers[0].single()
    } else {
        owned.buffers.iter().all(|buffer| buffer.single())
    };
    let result = py.detach(|| {
        let views: Vec<_> = owned.buffers.iter().map(|b| b.as_view()).collect();
        evaluate_views(kind, &views, owned.cells, single)
    });
    Ok(numeric_grid::output_buffer(py, &owned.shape, result))
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(derive_map_diagnostic, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use numpy::{
        ndarray::{Array2, ShapeBuilder},
        IntoPyArray, PyArrayDyn, PyArrayMethods,
    };

    #[test]
    fn derive_map_diagnostic_detaches_on_typed_snapshots_across_layouts() {
        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| {
            let c_cape =
                Array2::from_shape_vec((2, 3), vec![800.0f32, 1600.0, 2400.0, 0.0, 400.0, 3200.0])
                    .unwrap()
                    .into_dyn()
                    .into_pyarray(py);
            let f_cape = Array2::from_shape_vec(
                (2, 3).f(),
                vec![800.0f32, 0.0, 1600.0, 400.0, 2400.0, 3200.0],
            )
            .unwrap()
            .into_dyn()
            .into_pyarray(py);
            let scalar_srh = Array2::from_elem((1, 1), 200.0f32)
                .into_dyn()
                .into_pyarray(py);

            let out_c = derive_map_diagnostic(
                py,
                "ehi",
                vec![
                    c_cape.extract::<NumericGrid<'_>>().unwrap(),
                    scalar_srh.extract::<NumericGrid<'_>>().unwrap(),
                ],
            )
            .unwrap();
            let out_f = derive_map_diagnostic(
                py,
                "ehi",
                vec![
                    f_cape.extract::<NumericGrid<'_>>().unwrap(),
                    scalar_srh.extract::<NumericGrid<'_>>().unwrap(),
                ],
            )
            .unwrap();
            let arr_c = out_c.bind(py).cast::<PyArrayDyn<f32>>().unwrap();
            let arr_f = out_f.bind(py).cast::<PyArrayDyn<f32>>().unwrap();
            assert_eq!(arr_c.readonly().as_array(), arr_f.readonly().as_array());
        });
    }
}
