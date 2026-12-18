//! Exact content snapshots invalidate metric caches after in-place profile edits.

use numpy::{PyReadonlyArrayDyn, PyUntypedArrayMethods};
use pyo3::{
    exceptions::{PyAttributeError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyBytes, PyString, PyTuple},
};
use ring::digest::{digest, Context, Digest, SHA256};

fn interned_columns(py: Python<'_>) -> [&Bound<'_, PyString>; 8] {
    [
        pyo3::intern!(py, "pres"),
        pyo3::intern!(py, "hght"),
        pyo3::intern!(py, "tmpc"),
        pyo3::intern!(py, "dwpc"),
        pyo3::intern!(py, "wdir"),
        pyo3::intern!(py, "wspd"),
        pyo3::intern!(py, "u"),
        pyo3::intern!(py, "v"),
    ]
}

enum Buffer<'py> {
    Python(Bound<'py, PyBytes>),
    Owned(Vec<u8>),
    Zeroes(usize),
}

fn sha256_zeroes(count: usize) -> Digest {
    const ZEROS: [u8; 4096] = [0u8; 4096];
    let mut ctx = Context::new(&SHA256);
    let mut remaining = count;
    while remaining >= ZEROS.len() {
        ctx.update(&ZEROS);
        remaining -= ZEROS.len();
    }
    if remaining > 0 {
        ctx.update(&ZEROS[..remaining]);
    }
    ctx.finish()
}

struct Arrays<'py> {
    numpy: Bound<'py, PyModule>,
    masked: Bound<'py, PyAny>,
    ndarray_type: Bound<'py, PyAny>,
    masked_type: Bound<'py, PyAny>,
    nomask: Bound<'py, PyAny>,
}

enum Column<'py> {
    Absent,
    Opaque(Bound<'py, PyAny>, Bound<'py, PyAny>),
    Numeric {
        shape: Bound<'py, PyAny>,
        dtype: Bound<'py, PyAny>,
        data: Buffer<'py>,
        mask: Buffer<'py>,
    },
}

fn attribute<'py>(
    profile: &Bound<'py, PyAny>,
    name: &Bound<'py, PyString>,
) -> PyResult<Bound<'py, PyAny>> {
    match profile.getattr(name) {
        Ok(value) => Ok(value),
        Err(error) if error.is_instance_of::<PyAttributeError>(profile.py()) => {
            Ok(profile.py().None().into_bound(profile.py()))
        }
        Err(error) => Err(error),
    }
}

fn snapshot<'py>(arrays: &Arrays<'py>, raw: &Bound<'py, PyAny>) -> PyResult<Column<'py>> {
    let numpy = &arrays.numpy;
    if raw.is_none() {
        return Ok(Column::Absent);
    }
    let py = raw.py();
    let converted = || -> PyResult<Column<'py>> {
        let kind = raw.get_type();
        let plain = kind.is(&arrays.ndarray_type);
        if plain || kind.is(&arrays.masked_type) {
            let parsed: PyResult<PyReadonlyArrayDyn<'_, f64>> = raw.extract().map_err(Into::into);
            match parsed {
                Ok(values) => {
                    let count = values.len();
                    let mut data = Vec::with_capacity(count.saturating_mul(size_of::<f64>()));
                    if let Some(slice) = values
                        .is_c_contiguous()
                        .then(|| values.as_slice().ok())
                        .flatten()
                    {
                        for &value in slice {
                            data.extend_from_slice(&value.to_ne_bytes());
                        }
                    } else {
                        for &value in values.as_array() {
                            data.extend_from_slice(&value.to_ne_bytes());
                        }
                    }
                    let mask = if plain {
                        Buffer::Zeroes(count)
                    } else {
                        let mask = raw.getattr(pyo3::intern!(py, "_mask"))?;
                        if mask.is(&arrays.nomask) {
                            Buffer::Zeroes(count)
                        } else {
                            Buffer::Python(
                                numpy
                                    .call_method1(pyo3::intern!(py, "ascontiguousarray"), (mask,))?
                                    .call_method0(pyo3::intern!(py, "tobytes"))?
                                    .cast_into::<PyBytes>()?,
                            )
                        }
                    };
                    let mut shape = values.shape().to_vec();
                    if shape.is_empty() {
                        shape.push(1);
                    }
                    let dtype = if cfg!(target_endian = "little") {
                        pyo3::intern!(py, "<f8")
                    } else {
                        pyo3::intern!(py, ">f8")
                    };
                    return Ok(Column::Numeric {
                        shape: PyTuple::new(py, shape)?.into_any(),
                        dtype: dtype.clone().into_any(),
                        data: Buffer::Owned(data),
                        mask,
                    });
                }
                Err(error) if error.is_instance_of::<PyTypeError>(py) => (),
                Err(error) => return Err(error),
            }
        }
        let masked = &arrays.masked;
        let ascontiguous = pyo3::intern!(py, "ascontiguousarray");
        let tobytes = pyo3::intern!(py, "tobytes");
        let column = masked.call_method1(pyo3::intern!(py, "asarray"), (raw,))?;
        let data = numpy.call_method1(
            ascontiguous,
            (masked.call_method1(pyo3::intern!(py, "getdata"), (&column,))?,),
        )?;
        let mask = numpy.call_method1(
            ascontiguous,
            (masked.call_method1(pyo3::intern!(py, "getmaskarray"), (&column,))?,),
        )?;
        Ok(Column::Numeric {
            shape: data.getattr(pyo3::intern!(py, "shape"))?,
            dtype: data
                .getattr(pyo3::intern!(py, "dtype"))?
                .getattr(pyo3::intern!(py, "str"))?,
            data: Buffer::Python(data.call_method0(tobytes)?.cast_into::<PyBytes>()?),
            mask: Buffer::Python(mask.call_method0(tobytes)?.cast_into::<PyBytes>()?),
        })
    };
    match converted() {
        Ok(column) => Ok(column),
        Err(error)
            if error.is_instance_of::<PyTypeError>(py)
                || error.is_instance_of::<PyValueError>(py) =>
        {
            Ok(Column::Opaque(
                PyModule::import(py, "builtins")?.call_method1(pyo3::intern!(py, "id"), (raw,))?,
                raw.repr()?.into_any(),
            ))
        }
        Err(error) => Err(error),
    }
}

enum OwnedSlice<'a> {
    Bytes(&'a [u8]),
    Zeroes(usize),
}

impl OwnedSlice<'_> {
    fn sha256(&self) -> Digest {
        match self {
            Self::Bytes(slice) => digest(&SHA256, slice),
            Self::Zeroes(count) => sha256_zeroes(*count),
        }
    }
}

impl<'py> Buffer<'py> {
    fn as_input(&self) -> OwnedSlice<'_> {
        match self {
            Self::Python(bytes) => OwnedSlice::Bytes(bytes.as_bytes()),
            Self::Owned(bytes) => OwnedSlice::Bytes(bytes),
            Self::Zeroes(count) => OwnedSlice::Zeroes(*count),
        }
    }
}

#[pyfunction]
fn profile_metric_signature<'py>(
    py: Python<'py>,
    profile: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    let numpy = PyModule::import(py, "numpy")?;
    let masked = numpy.getattr(pyo3::intern!(py, "ma"))?;
    let arrays = Arrays {
        ndarray_type: numpy.getattr(pyo3::intern!(py, "ndarray"))?,
        masked_type: masked.getattr(pyo3::intern!(py, "MaskedArray"))?,
        nomask: masked.getattr(pyo3::intern!(py, "nomask"))?,
        numpy,
        masked,
    };
    let column_names = interned_columns(py);
    let mut columns = Vec::with_capacity(column_names.len());
    for name in column_names {
        let attr = attribute(profile, name)?;
        columns.push(snapshot(&arrays, &attr)?);
    }
    let bytes: Vec<_> = columns
        .iter()
        .filter_map(|column| match column {
            Column::Numeric { data, mask, .. } => Some((data.as_input(), mask.as_input())),
            _ => None,
        })
        .collect();
    // These slices borrow immutable snapshots held alive by `columns`.
    // Raw NumPy arrays are never borrowed while the interpreter is detached.
    let digests: Vec<_> = py.detach(|| {
        bytes
            .iter()
            .map(|(data, mask)| (data.sha256(), mask.sha256()))
            .collect()
    });
    let mut digests = digests.into_iter();
    let mut signatures = Vec::with_capacity(column_names.len() + 1);
    signatures.push(attribute(
        profile,
        pyo3::intern!(py, "_sharpmod_metrics_revision"),
    )?);
    for (py_name, column) in column_names.into_iter().zip(columns) {
        let py_name = py_name.clone().into_any();
        let entry = match column {
            Column::Absent => PyTuple::new(py, [py_name, py.None().into_bound(py)])?,
            Column::Opaque(identity, representation) => {
                PyTuple::new(py, [py_name, identity, representation])?
            }
            Column::Numeric { shape, dtype, .. } => {
                let (data, mask) = digests
                    .next()
                    .expect("one digest for each numeric snapshot");
                PyTuple::new(
                    py,
                    [
                        py_name,
                        shape,
                        dtype,
                        PyBytes::new(py, data.as_ref()).into_any(),
                        PyBytes::new(py, mask.as_ref()).into_any(),
                    ],
                )?
            }
        };
        signatures.push(entry.into_any());
    }
    PyTuple::new(py, signatures)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(profile_metric_signature, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pyo3::{ffi::c_str, types::PyDict};

    #[test]
    fn direct_numeric_snapshots_equal_general_numpy_snapshots() {
        Python::initialize();
        Python::attach(|py| {
            let native = PyModule::new(py, "fingerprint_direct_test").unwrap();
            register(&native).unwrap();
            let scope = PyDict::new(py);
            scope.set_item("native", native).unwrap();
            py.run(c_str!(r#"
import numpy as np
from types import SimpleNamespace
class General(np.ndarray):
    pass
class GeneralMasked(np.ma.MaskedArray):
    pass
for raw in [np.array(3.), np.empty((0, 2)), np.arange(30.).reshape(5,6).T[:,::-1],
            np.arange(30.).reshape(5,6).T, np.asfortranarray(np.arange(30.).reshape(5,6)),
            np.array([-0., np.nan, np.inf]),
            np.ma.array([1.,2.,3.]), np.ma.array([1.,2.,3.],mask=[False,True,False]),
            np.ma.array(np.arange(30.).reshape(5,6).T),
            np.ma.array(np.arange(30.).reshape(5,6).T, mask=(np.arange(30)%2==0).reshape(5,6).T),
            np.ma.array(3.,mask=True)]:
    general = raw.view(GeneralMasked if isinstance(raw,np.ma.MaskedArray) else General)
    assert native.profile_metric_signature(SimpleNamespace(tmpc=raw)) == native.profile_metric_signature(SimpleNamespace(tmpc=general))
assert native.profile_metric_signature(SimpleNamespace(tmpc=np.arange(6.).reshape(3, 2))) != native.profile_metric_signature(SimpleNamespace(tmpc=np.arange(6.).reshape(2, 3).T))
"#), Some(&scope), Some(&scope)).unwrap();
        });
    }

    #[test]
    fn fingerprint_invalidation_matches_python_for_data_masks_shapes_and_revisions() {
        Python::initialize();
        Python::attach(|py| {
            let native = PyModule::new(py, "fingerprint_test").unwrap();
            register(&native).unwrap();
            let scope = PyDict::new(py);
            scope.set_item("native", native).unwrap();
            py.run(c_str!(r#"
from types import SimpleNamespace
from unittest.mock import patch
from sharpmod.analysis import profile_metrics as api
import numpy as np

def reference(profile):
    with patch.object(api, '_native_metric_operation', return_value=None):
        return api._profile_signature(profile)

for dtype in ['f8', 'f4', '>f8', 'i4', 'U4', 'complex128']:
    values = np.arange(40).astype(dtype).reshape(5,8).T[:, ::-1]
    values.setflags(write=False)
    profile = SimpleNamespace(tmpc=values, dwpc=np.ma.array([1.,2.,3.], mask=[False,True,False]))
    before, expected = native.profile_metric_signature(profile), reference(profile)
    assert before == native.profile_metric_signature(profile)
    profile.dwpc.mask[0] = True
    assert (before != native.profile_metric_signature(profile)) == (expected != reference(profile))
    before, expected = native.profile_metric_signature(profile), reference(profile)
    profile.tmpc = values.copy().reshape(-1)
    assert (before != native.profile_metric_signature(profile)) == (expected != reference(profile))
    before, expected = native.profile_metric_signature(profile), reference(profile)
    profile._sharpmod_metrics_revision = 2
    assert (before != native.profile_metric_signature(profile)) == (expected != reference(profile))
    np.testing.assert_array_equal(values, np.arange(40).astype(dtype).reshape(5,8).T[:, ::-1])

profile = SimpleNamespace(tmpc=np.array([0., np.nan, np.inf, -9999.]))
for new_value in [-0., 1., float('inf'), -9998.]:
    before, expected = native.profile_metric_signature(profile), reference(profile)
    profile.tmpc[0] = new_value
    assert (before != native.profile_metric_signature(profile)) == (expected != reference(profile))
class Opaque:
    def __array__(self, *args, **kwargs):
        raise ValueError('not a numeric column')
profile.u = Opaque()
assert native.profile_metric_signature(profile) == native.profile_metric_signature(profile)
assert native.profile_metric_signature(SimpleNamespace()) == (None,) + tuple((field, None) for field in ['pres','hght','tmpc','dwpc','wdir','wspd','u','v'])
"#), Some(&scope), Some(&scope)).unwrap();
        });
    }

    #[test]
    fn sha256_zeroes_matches_full_zero_buffer_across_chunk_boundaries() {
        for count in [0, 1, 63, 64, 65, 4095, 4096, 4097, 8192, 10_000] {
            let full = vec![0u8; count];
            assert_eq!(
                sha256_zeroes(count).as_ref(),
                digest(&SHA256, &full).as_ref(),
                "mismatch at {count}"
            );
        }
    }
}
