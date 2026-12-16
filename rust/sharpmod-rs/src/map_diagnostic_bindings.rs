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
    let grids = numeric_grid::broadcast_views(&values)?;
    // Detach for heavy transcendental ThetaE and whenever inputs were already
    // materialized; fast arithmetic diagnostics borrow contiguous slices under
    // the GIL and yield once borrowed views are dropped.
    if matches!(kind, Diagnostic::ThetaE) || grids.all_owned() {
        let owned = grids.into_owned();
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
        return Ok(numeric_grid::output_buffer(py, &owned.shape, result));
    }
    let views: Vec<_> = grids.buffers.iter().map(|b| b.as_view()).collect();
    let single = if precipitation {
        views[0].single()
    } else {
        views.iter().all(|view| view.single())
    };
    let result = evaluate_views(kind, &views, grids.cells, single);
    let shape = grids.shape;
    drop(views);
    drop(grids.buffers);
    drop(values);
    py.detach(|| {});
    Ok(numeric_grid::output_buffer(py, &shape, result))
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(derive_map_diagnostic, module)?)?;
    Ok(())
}
