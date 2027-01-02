//! Owned profile columns and masked scalars at the scientific Python boundary.

use numpy::PyReadonlyArray1;
use pyo3::{prelude::*, types::PyDict};

/// Keep the same narrow warning policy as profile construction when calling
/// SHARPpy directly. Its interpolators use ma.masked as NumPy's numeric bounds.
#[must_use]
pub(crate) struct SharppyNumerics<'py>(Bound<'py, PyAny>);

impl<'py> SharppyNumerics<'py> {
    pub(crate) fn enter(py: Python<'py>) -> PyResult<Self> {
        let context = py
            .import("sharpmod.upstream.upstream_warnings")?
            .call_method0("known_sharppy_numerical_warnings")?;
        context.call_method0("__enter__")?;
        Ok(Self(context))
    }
}

impl Drop for SharppyNumerics<'_> {
    fn drop(&mut self) {
        let py = self.0.py();
        if let Err(err) = self
            .0
            .call_method1("__exit__", (py.None(), py.None(), py.None()))
        {
            err.write_unraisable(py, Some(&self.0));
        }
    }
}

pub(crate) fn masked_number(
    value: &Bound<'_, PyAny>,
    masked: &Bound<'_, PyModule>,
) -> PyResult<Option<f64>> {
    if masked.call_method1("is_masked", (value,))?.is_truthy()? {
        Ok(None)
    } else {
        value.extract().map(Some)
    }
}

pub(crate) fn column(
    prepare: &Bound<'_, PyAny>,
    value: &Bound<'_, PyAny>,
    name: &str,
) -> PyResult<Vec<f64>> {
    let keywords = PyDict::new(prepare.py());
    keywords.set_item("name", name)?;
    let array = prepare.call((value,), Some(&keywords))?;
    Ok(array
        .extract::<PyReadonlyArray1<'_, f64>>()?
        .as_slice()?
        .to_vec())
}

#[test]
fn sharppy_interpolation_warning_policy_is_scoped_even_on_error() {
    use pyo3::exceptions::PyUserWarning;

    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let warnings = py.import("warnings")?;
        let strict = warnings.call_method0("catch_warnings")?;
        strict.call_method0("__enter__")?;
        let result = (|| -> PyResult<()> {
            warnings.call_method1("simplefilter", ("error", py.get_type::<PyUserWarning>()))?;
            let warn = |message: &str, module: &str| {
                warnings.call_method1(
                    "warn_explicit",
                    (
                        message,
                        py.get_type::<PyUserWarning>(),
                        "interp.py",
                        1,
                        module,
                    ),
                )
            };
            let bounds = "Warning: converting a masked element to nan.";
            let numpy = "numpy.lib._function_base_impl";
            let outcome = (|| -> PyResult<()> {
                let _numerics = SharppyNumerics::enter(py)?;
                warn(bounds, numpy)?;
                assert!(warn(bounds, "sharpmod")
                    .unwrap_err()
                    .is_instance_of::<PyUserWarning>(py));
                warn("unexpected interpolation warning", numpy)?;
                Ok(())
            })();
            let error = outcome.unwrap_err();
            assert!(error.is_instance_of::<PyUserWarning>(py));
            assert_eq!(
                error.value(py).str()?.to_str()?,
                "unexpected interpolation warning"
            );
            assert!(warn(bounds, numpy)
                .unwrap_err()
                .is_instance_of::<PyUserWarning>(py));
            Ok(())
        })();
        strict.call_method1("__exit__", (py.None(), py.None(), py.None()))?;
        result
    })
    .unwrap();
}
