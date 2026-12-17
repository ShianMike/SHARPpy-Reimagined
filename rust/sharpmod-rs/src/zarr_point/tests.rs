use super::*;
#[test]
fn zarr_geometry_rejects_bad_chunks_and_handles_partial_edges() {
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let meta = PyDict::new(py);
        meta.set_item("shape", [5, 7])?;
        meta.set_item("chunks", [3, 4])?;
        assert_eq!(geometry(&meta, 4, 6)?, ([3, 4], [2, 3], [1, 2]));
        assert!(geometry(&meta, 5, 0).is_err());
        meta.set_item("chunks", [0, 4])?;
        assert!(geometry(&meta, 0, 0).is_err());
        Ok(())
    })
    .unwrap();
}

#[test]
fn archive_failures_allow_grib_fallback_but_cancellation_stops() {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        use pyo3::types::{PyBytes, PyCFunction};

        let api = PyModule::import(py, "sharpmod.providers.hrrr_zarr")?;
        let unavailable = api.getattr("ZarrBackendUnavailable")?;
        let cancelled = api.getattr("DownloadCancelled")?;
        let run = PyModule::import(py, "datetime")?
            .getattr("datetime")?
            .call1((2026, 6, 25, 6))?;
        let options = PyDict::new(py);

        let missing = PyModule::import(py, "sharpmod.providers.hrrr_field")?
            .getattr("HrrrFieldUnavailable")?;
        for (raised, expected, should_wrap) in [
            (&missing, &unavailable, true),
            (&cancelled, &cancelled, false),
            (&unavailable, &unavailable, false),
        ] {
            let failure = PyErr::from_value(raised.call1(("test archive failure",))?);
            options.set_item(
                "get_bytes",
                PyCFunction::new_closure(py, None, None, move |args, _| {
                    Err::<(), _>(failure.clone_ref(args.py()))
                })?,
            )?;
            let failure = fetch::fetch_hrrr_zarr_native(py, &run, 0, 36.68, -95.66, &options)
                .expect_err("missing archive or cancellation");
            assert!(failure.is_instance(py, expected), "{failure}");
            if should_wrap {
                assert!(failure.cause(py).is_some_and(|e| e.is_instance(py, raised)));
            } else {
                assert!(failure.cause(py).is_none());
            }
        }
        options.set_item(
            "get_bytes",
            PyCFunction::new_closure(py, None, None, |args, _| {
                PyBytes::new(args.py(), b"invalid metadata response").unbind()
            })?,
        )?;
        let failure = fetch::fetch_hrrr_zarr_native(py, &run, 0, 36.68, -95.66, &options)
            .expect_err("invalid archive metadata");
        assert!(failure.is_instance(py, &unavailable), "{failure}");
        Ok(())
    })
    .unwrap();
}

#[test]
fn zarr_planning_decode_and_normalization_cover_f32_edge_and_surface_fast_paths() {
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        use pyo3::types::PyBytes;

        let metadata = PyDict::new(py);
        let chunk_meta = |order: &str, dtype: &str| -> PyResult<Bound<'_, PyDict>> {
            let d = PyDict::new(py);
            d.set_item("shape", [5, 7])?;
            d.set_item("chunks", [3, 4])?;
            d.set_item("dtype", dtype)?;
            d.set_item("order", order)?;
            d.set_item("compressor", py.None())?;
            d.set_item("filters", Vec::<Py<PyAny>>::new())?;
            Ok(d)
        };
        for mb in [1000, 850, 500] {
            for var in ["HGT", "TMP", "UGRD", "VGRD", "RH", "VVEL"] {
                metadata.set_item(
                    format!("{mb}mb/{var}/{mb}mb/{var}/.zarray"),
                    chunk_meta("C", "<f8")?,
                )?;
            }
            metadata.set_item(
                format!("{mb}mb/EXTRA/{mb}mb/.zarray"),
                chunk_meta("C", "<f8")?,
            )?;
        }
        let plan = hrrr_pressure_plan(py, &metadata)?;
        assert_eq!(
            plan.getattr("levels")?.extract::<Vec<f64>>()?,
            [1000., 850., 500.]
        );

        let mut f32_bytes = Vec::with_capacity(6 * 4);
        for v in [10.0f32, 20.0, 30.0, 40.0, 50.0, 60.0] {
            f32_bytes.extend_from_slice(&v.to_le_bytes());
        }
        let edge_meta = chunk_meta("C", "<f4")?;
        let val =
            decode_hrrr_zarr_point(py, PyBytes::new(py, &f32_bytes).as_any(), &edge_meta, 4, 6)?;
        assert_eq!(val, 60.0);

        let f_order_meta = chunk_meta("F", "<f4")?;
        let val_f = decode_hrrr_zarr_point(
            py,
            PyBytes::new(py, &f32_bytes).as_any(),
            &f_order_meta,
            4,
            5,
        )?;
        assert_eq!(val_f, 40.0);

        let scope = PyDict::new(py);
        py.run(
            pyo3::ffi::c_str!(
                r#"
import datetime as dt
import numpy as np
from sharpmod.providers import hrrr_zarr

surface_meta = {path: {'shape': [10, 10], 'chunks': [5, 5]} for path in hrrr_zarr._SURFACE_ARRAY_PATHS.values()}
missing_key = next(iter(hrrr_zarr._SURFACE_ARRAY_PATHS.values()))
incomplete_surface_meta = dict(surface_meta)
incomplete_surface_meta[missing_key] = None

levels_c = np.array([1000.0, 850.0, 500.0])
cols_c = {
    'HGT': np.array([100.0, 1500.0, 5500.0]),
    'TMP': np.array([295.0, 285.0, 255.0]),
    'UGRD': np.array([5.0, 10.0, 20.0]),
    'VGRD': np.array([0.0, 5.0, 10.0]),
    'RH': np.array([80.0, 60.0, 40.0]),
}
levels_s = np.array([1000.0, 0.0, 850.0, 0.0, 500.0])[::2]
cols_s = {k: np.array([v[0], 999.0, v[1], 999.0, v[2]])[::2] for k, v in cols_c.items()}
run_dt = dt.datetime(2026, 6, 25, 6)
"#
            ),
            Some(&scope),
            Some(&scope),
        )?;
        let surface_meta = scope
            .get_item("surface_meta")?
            .unwrap()
            .cast_into::<PyDict>()?;
        let surface_plan = hrrr_surface_plan(py, &surface_meta)?;
        assert_eq!(surface_plan.getattr("arrays")?.len()?, surface_meta.len());
        let incomplete_surface = scope
            .get_item("incomplete_surface_meta")?
            .unwrap()
            .cast_into::<PyDict>()?;
        assert!(hrrr_surface_plan(py, &incomplete_surface).is_err());

        let ds_c = normalize::point_dataset(
            py,
            &scope.get_item("levels_c")?.unwrap(),
            &scope.get_item("cols_c")?.unwrap().cast_into::<PyDict>()?,
            35.0,
            -97.0,
            &scope.get_item("run_dt")?.unwrap(),
            35.0,
            -97.0,
            None,
        )?;
        let ds_s = normalize::point_dataset(
            py,
            &scope.get_item("levels_s")?.unwrap(),
            &scope.get_item("cols_s")?.unwrap().cast_into::<PyDict>()?,
            35.0,
            -97.0,
            &scope.get_item("run_dt")?.unwrap(),
            35.0,
            -97.0,
            None,
        )?;
        let arr_c = ds_c.getattr("decoded")?.getattr("matrix")?;
        let arr_s = ds_s.getattr("decoded")?.getattr("matrix")?;
        assert!(PyModule::import(py, "numpy")?
            .call_method1("array_equal", (arr_c, arr_s))?
            .is_truthy()?);
        Ok(())
    })
    .unwrap();
}
