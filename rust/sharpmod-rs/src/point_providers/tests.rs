use super::*;
#[test]
fn point_fields_preserve_nulls_suffixes_and_surface_height_bracketing() {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let data = PyDict::new(py);
        data.set_item("temperature_model", vec![Some(3.), None, Some(f64::NAN)])?;
        assert_eq!(
            openmeteo::openmeteo_hourly_value(&data, "temperature", 0, "model")?,
            Some(3.)
        );
        assert_eq!(
            openmeteo::openmeteo_hourly_value(&data, "temperature", 1, "model")?,
            None
        );
        assert_eq!(
            openmeteo::openmeteo_hourly_value(&data, "temperature", 2, "model")?,
            None
        );
        assert_eq!(
            openmeteo::openmeteo_hourly_value(&data, "temperature", 3, "model")?,
            None
        );
        let height = openmeteo::openmeteo_surface_height(
            vec![(1000., 100.), (900., 1000.), (800., 2000.)],
            950.,
        )?;
        let expected =
            100. + 900. * (950_f64.ln() - 1000_f64.ln()) / (900_f64.ln() - 1000_f64.ln());
        assert!((height - expected).abs() < 1e-10);
        assert!(
            openmeteo::openmeteo_surface_height(vec![(1000., 100.), (1000., 200.)], 950.).is_err()
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn openmeteo_hourly_and_surface_height_bit_parity_with_reference() {
    fn ref_hourly_value(
        hourly: &Bound<'_, PyDict>,
        name: &str,
        index: usize,
        api_model: &str,
    ) -> PyResult<Option<f64>> {
        let py = hourly.py();
        let value = hourly
            .get_item(name)?
            .filter(|v| !v.is_none())
            .or(hourly.get_item(format!("{name}_{api_model}"))?);
        let Some(series) = value else {
            return Ok(None);
        };
        if !series.is_instance_of::<pyo3::types::PyList>()
            && !series.is_instance_of::<pyo3::types::PyTuple>()
        {
            return Ok(None);
        }
        if index >= series.len()? {
            return Ok(None);
        }
        let value = series.get_item(index)?;
        if value.is_none() {
            return Ok(None);
        }
        Ok(py
            .get_type::<pyo3::types::PyFloat>()
            .call1((value,))
            .and_then(|v| v.extract::<f64>())
            .ok()
            .filter(|v| v.is_finite()))
    }

    fn ref_surface_height(pairs: &[(f64, f64)], pressure: f64) -> Result<f64, &'static str> {
        let compute = || -> Option<f64> {
            if pairs.len() < 2 || pressure <= 0. {
                return None;
            }
            let pair = pairs
                .windows(2)
                .find(|p| p[0].0 >= pressure && pressure >= p[1].0)
                .unwrap_or_else(|| {
                    if pressure > pairs[0].0 {
                        &pairs[..2]
                    } else {
                        &pairs[pairs.len() - 2..]
                    }
                });
            let [(p1, h1), (p2, h2)] = pair else {
                unreachable!()
            };
            if *p1 <= 0. || *p2 <= 0. || p1 == p2 {
                return None;
            }
            let result = h1 + (h2 - h1) / (p2.ln() - p1.ln()) * (pressure.ln() - p1.ln());
            result.is_finite().then_some(result)
        };
        compute().ok_or("Open-Meteo pressure levels are unusable for a surface height")
    }

    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let hourly = PyDict::new(py);
        let big_int = py.eval(c"10**400", None, None)?;
        let items = pyo3::types::PyList::new(
            py,
            [
                (-0.0_f64).into_pyobject(py)?.into_any(),
                0.0_f64.into_pyobject(py)?.into_any(),
                f64::NAN.into_pyobject(py)?.into_any(),
                f64::INFINITY.into_pyobject(py)?.into_any(),
                f64::NEG_INFINITY.into_pyobject(py)?.into_any(),
                (-42_i64).into_pyobject(py)?.into_any(),
                "-0.0".into_pyobject(py)?.into_any(),
                "12.75".into_pyobject(py)?.into_any(),
                "bad".into_pyobject(py)?.into_any(),
                true.into_pyobject(py)?.to_owned().into_any(),
                py.None().into_bound(py),
                big_int,
            ],
        )?;
        hourly.set_item("temperature_2m", &items)?;
        hourly.set_item(
            "vent_10m_modèle_α",
            pyo3::types::PyTuple::new(py, [3.5_f64, -0.0_f64])?,
        )?;
        hourly.set_item("empty_var", pyo3::types::PyList::empty(py))?;
        hourly.set_item("null_primary", py.None())?;
        hourly.set_item("null_primary_modèle_α", vec![7.25_f64])?;
        hourly.set_item("scalar_var", 99.0_f64)?;
        let sub_list = py.eval(
            c"(lambda: (type('SubList', (list,), {})([4.5, -0.0])))()",
            None,
            None,
        )?;
        hourly.set_item("sublist_var", sub_list)?;

        for key in [
            "temperature_2m",
            "vent_10m",
            "empty_var",
            "null_primary",
            "scalar_var",
            "sublist_var",
            "missing_key",
        ] {
            for idx in 0..15 {
                let expected = ref_hourly_value(&hourly, key, idx, "modèle_α")?;
                let actual = openmeteo::openmeteo_hourly_value(&hourly, key, idx, "modèle_α")?;
                assert_eq!(
                    expected.map(f64::to_bits),
                    actual.map(f64::to_bits),
                    "mismatch for key={key} idx={idx}"
                );
            }
        }

        let pair_cases: &[&[(f64, f64)]] = &[
            &[],
            &[(1000.0, 110.0)],
            &[(1000.0, 110.0), (1000.0, 200.0)],
            &[
                (1000.0, -0.0),
                (925.0, 760.0),
                (850.0, 1480.0),
                (500.0, 5600.0),
            ],
            &[(1000.0, 100.0), (-850.0, 1500.0)],
            &[(1000.0, f64::NAN), (850.0, 1500.0)],
        ];
        let test_pressures = [
            -0.0,
            0.0,
            -10.0,
            1013.25,
            1000.0,
            960.5,
            850.0,
            300.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for pairs in pair_cases {
            for &p in &test_pressures {
                let r = ref_surface_height(pairs, p);
                let o = openmeteo::openmeteo_surface_height(pairs.to_vec(), p);
                match (r, o) {
                    (Ok(rv), Ok(ov)) => assert_eq!(rv.to_bits(), ov.to_bits()),
                    (Err(re), Err(oe)) => assert_eq!(oe.value(py).to_string(), re),
                    (lhs, rhs) => panic!("mismatch for p={p}: ref={lhs:?}, opt={rhs:?}"),
                }
            }
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn geomet_median_and_profile_rows_bit_parity_with_reference() {
    fn ref_median(mut v: Vec<f64>) -> f64 {
        v.sort_by(f64::total_cmp);
        let n = v.len();
        if n.is_multiple_of(2) {
            (v[n / 2 - 1] + v[n / 2]) * 0.5
        } else {
            v[n / 2]
        }
    }

    fn ref_rows(
        levels: &[u16],
        data: &std::collections::HashMap<(String, Option<u16>), f64>,
        surface_height: f64,
    ) -> (Vec<[f64; 9]>, usize) {
        let get = |name: &str, level: Option<u16>| {
            data.get(&(name.to_owned(), level))
                .copied()
                .unwrap_or(f64::NAN)
        };
        let mut rows = Vec::new();
        for &level in levels {
            let p = f64::from(level);
            let q = get("SpecificHumidity", Some(level));
            let vapor = q * p / (0.622 + 0.378 * q);
            let l = (vapor.max(1e-6) / 6.112).ln();
            let dew = 243.04 * l / (17.625 - l);
            let dir = get("WindDir", Some(level));
            let speed = get("WindSpeed", Some(level));
            let r = dir.to_radians();
            rows.push([
                p,
                get("GeopotentialHeight", Some(level)),
                get("AirTemp", Some(level)),
                dew,
                dir,
                speed * 1.94384449,
                get("VerticalVelocity", Some(level)),
                -speed * r.sin(),
                -speed * r.cos(),
            ]);
        }
        let fetched = rows.len();
        rows.retain(|row| row[1] > surface_height);
        let removed = fetched - rows.len();
        (rows, removed)
    }

    let nan_a = f64::from_bits(0x7ff8_0000_0000_0001);
    let nan_b = f64::from_bits(0x7ff8_0000_0000_0042);
    let neg_nan = f64::from_bits(0xfff8_0000_0000_0007);
    let median_cases: &[&[f64]] = &[
        &[-0.0],
        &[0.0],
        &[-0.0, -0.0],
        &[0.0, -0.0],
        &[0.0, -0.0, -0.0],
        &[-0.0, 0.0, 0.0],
        &[nan_b, nan_a],
        &[nan_b, nan_a, 1.0],
        &[nan_a, neg_nan, -1.0],
        &[neg_nan, f64::NEG_INFINITY, -0.0, 0.0, f64::INFINITY, nan_a],
        &[45.5, 45.25, 45.5, 45.5, 45.125, 45.75, 45.5],
    ];
    let mut scratch = Vec::new();
    for case in median_cases {
        let r = ref_median(case.to_vec());
        let o = geomet::median_total_cmp(case, &mut scratch);
        // Adding two NaNs can propagate either payload. Test the partition
        // itself bit-for-bit and the arithmetic result by its classification.
        if case.len().is_multiple_of(2) && r.is_nan() {
            assert!(o.is_nan(), "expected a NaN median on {case:?}");
            let mut sorted = case.to_vec();
            sorted.sort_by(f64::total_cmp);
            let mid = case.len() / 2;
            let lower = scratch[..mid].iter().max_by(|a, b| a.total_cmp(b)).unwrap();
            assert_eq!(lower.to_bits(), sorted[mid - 1].to_bits());
            assert_eq!(scratch[mid].to_bits(), sorted[mid].to_bits());
        } else {
            assert_eq!(r.to_bits(), o.to_bits(), "median bit mismatch on {case:?}");
        }
    }

    let levels = [1015_u16, 1000, 975, 850, 700, 500];
    let level_data = [
        [95.0, 14.0, 0.008, 180.0, 5.0, -0.1],
        [113.41721, 13.0, -0.0, -0.0, -0.0, f64::NAN],
        [f64::NAN, 11.0, 0.006, 210.0, 8.0, -0.2],
        [1480.0, 6.5, 0.005, 240.0, 15.0, -0.5],
        [3010.0, -2.0, 0.0, 270.0, 22.0, f64::NAN],
        [5580.0, -18.5, 0.0012, 295.0, 35.0, 0.4],
    ];
    let names = [
        "GeopotentialHeight",
        "AirTemp",
        "SpecificHumidity",
        "WindDir",
        "WindSpeed",
        "VerticalVelocity",
    ];
    let mut map = std::collections::HashMap::new();
    for (&lvl, vals) in levels.iter().zip(&level_data) {
        for (&name, &val) in names.iter().zip(vals) {
            if !val.is_nan() || name != "VerticalVelocity" {
                map.insert((name.to_owned(), Some(lvl)), val);
            }
        }
    }
    for surface_h in [
        113.41721,
        -0.0,
        0.0,
        f64::NAN,
        f64::NEG_INFINITY,
        f64::INFINITY,
    ] {
        let (r_rows, r_rem) = ref_rows(&levels, &map, surface_h);
        let (o_rows, o_rem) = geomet::build_geomet_profile_rows(&levels, &level_data, surface_h);
        assert_eq!(r_rem, o_rem);
        assert_eq!(r_rows.len(), o_rows.len());
        for (rr, orow) in r_rows.iter().zip(&o_rows) {
            for col in 0..9 {
                assert_eq!(rr[col].to_bits(), orow[col].to_bits());
            }
        }
    }
}

#[test]
fn geomet_pool_acquisition_and_point_value_edge_cases() {
    assert!(matches!(
        geomet::acquire_geomet_pool(1).unwrap(),
        geomet::GeometPool::InlineSingle
    ));
    let p4a = geomet::acquire_geomet_pool(4).unwrap();
    let p4b = geomet::acquire_geomet_pool(4).unwrap();
    assert!(matches!(p4a, geomet::GeometPool::Shared(_)));
    assert!(matches!(p4b, geomet::GeometPool::Owned(_)));
    let ptr_a = p4a.thread_pool().unwrap() as *const rayon::ThreadPool;
    let ptr_b = p4b.thread_pool().unwrap() as *const rayon::ThreadPool;
    assert_ne!(ptr_a, ptr_b);
    drop(p4a);
    drop(p4b);
    let p4c = geomet::acquire_geomet_pool(4).unwrap();
    assert!(matches!(p4c, geomet::GeometPool::Shared(_)));
    let ptr_c = p4c.thread_pool().unwrap() as *const rayon::ThreadPool;
    assert_eq!(ptr_c, ptr_a);
    drop(p4c);

    // Simulated forked child PID must not lease parent's cached pool and must execute work in Owned pool.
    let parent_pid = std::process::id().max(1);
    let child_pid = parent_pid.wrapping_add(1).max(1);
    let child_pool = geomet::acquire_geomet_pool_for_pid(4, child_pid).unwrap();
    assert!(matches!(child_pool, geomet::GeometPool::Owned(_)));
    let ptr_child = child_pool.thread_pool().unwrap() as *const rayon::ThreadPool;
    assert_ne!(ptr_child, ptr_a);
    let parallel_sum: usize = child_pool.thread_pool().unwrap().install(|| {
        use rayon::prelude::*;
        (1..=16_usize).into_par_iter().sum()
    });
    assert_eq!(parallel_sum, 136);
    drop(child_pool);

    let p4d = geomet::acquire_geomet_pool_for_pid(4, parent_pid).unwrap();
    assert!(matches!(p4d, geomet::GeometPool::Shared(_)));
    assert_eq!(
        p4d.thread_pool().unwrap() as *const rayon::ThreadPool,
        ptr_a
    );
    drop(p4d);

    assert!(matches!(
        geomet::acquire_geomet_pool(9).unwrap(),
        geomet::GeometPool::Owned(_)
    ));

    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let eccc = PyModule::import(py, "sharpmod.providers.eccc_geomet")?;
        let cap = eccc.call_method1("get_capability", ("gdps",))?;
        let mock = PyModule::from_code(
            py,
            c"
from datetime import datetime, timezone

class SubFloat(float): pass
class SubInt(int): pass

class Resp:
    status_code = 200
    def __init__(self, payload):
        self._payload = payload
    def json(self):
        return self._payload

def make_get(val, lat=45.5, lon=-75.5, vtime='2026-05-01T12:00:00Z', rtime='2026-05-01T00:00:00Z'):
    def _get(url, params=None, headers=None, timeout=None):
        return Resp({
            'features': [{
                'properties': {
                    'value': val,
                    'time': vtime,
                    'dim_reference_time': rtime,
                },
                'geometry': {'coordinates': [lon, lat]},
            }]
        })
    return _get
",
            c"geomet_mock.py",
            c"geomet_mock",
        )?;
        let make_get = mock.getattr("make_get")?;
        let valid = "2026-05-01T12:00:00Z".into_pyobject(py)?;
        let reference = "2026-05-01T00:00:00Z".into_pyobject(py)?;
        let none = py.None().into_bound(py);

        // PyFloat (-0.0), PyInt, SubFloat, SubInt
        for py_val in [
            (-0.0_f64).into_pyobject(py)?.into_any(),
            12_i64.into_pyobject(py)?.into_any(),
            mock.getattr("SubFloat")?.call1((-0.0_f64,))?,
            mock.getattr("SubInt")?.call1((7_i64,))?,
        ] {
            let getter = make_get.call1((&py_val,))?;
            let pt = geomet::geomet_point_value(
                py,
                &cap,
                "AirTemp",
                Some(500),
                45.5,
                -75.5,
                &valid,
                &reference,
                &getter,
                &none,
            )?;
            let got: f64 = pt.getattr("value")?.extract()?;
            let expected: f64 = py_val.extract()?;
            assert_eq!(got.to_bits(), expected.to_bits());
        }

        // Oversized int -> RetrievalError("GeoMet returned no usable point value for ...")
        let big_int = py.eval(c"10**400", None, None)?;
        let big_err = geomet::geomet_point_value(
            py,
            &cap,
            "AirTemp",
            Some(500),
            45.5,
            -75.5,
            &valid,
            &reference,
            &make_get.call1((big_int,))?,
            &none,
        )
        .unwrap_err();
        assert!(big_err
            .value(py)
            .to_string()
            .starts_with("GeoMet returned no usable point value for "));

        // _as_utc failure inside parsed closure -> RetrievalError("GeoMet returned no usable point value for ...")
        let utc_err = geomet::geomet_point_value(
            py,
            &cap,
            "AirTemp",
            Some(500),
            45.5,
            -75.5,
            &valid,
            &reference,
            &make_get.call1((1.5_f64, 45.5, -75.5, "not-a-timestamp"))?,
            &none,
        )
        .unwrap_err();
        assert!(utc_err
            .value(py)
            .to_string()
            .starts_with("GeoMet returned no usable point value for "));

        // Non-finite value
        let nan_err = geomet::geomet_point_value(
            py,
            &cap,
            "AirTemp",
            Some(500),
            45.5,
            -75.5,
            &valid,
            &reference,
            &make_get.call1((f64::NAN,))?,
            &none,
        )
        .unwrap_err();
        assert!(nan_err
            .value(py)
            .to_string()
            .starts_with("GeoMet returned a non-finite value for "));

        // Invalid latitude
        let lat_err = geomet::geomet_point_value(
            py,
            &cap,
            "AirTemp",
            Some(500),
            45.5,
            -75.5,
            &valid,
            &reference,
            &make_get.call1((1.0_f64, 95.0_f64, -75.5_f64))?,
            &none,
        )
        .unwrap_err();
        assert_eq!(
            lat_err.value(py).to_string(),
            "GeoMet returned invalid point coordinates"
        );

        // Mismatched valid time
        let time_err = geomet::geomet_point_value(
            py,
            &cap,
            "AirTemp",
            Some(500),
            45.5,
            -75.5,
            &valid,
            &reference,
            &make_get.call1((1.0_f64, 45.5_f64, -75.5_f64, "2026-05-01T15:00:00Z"))?,
            &none,
        )
        .unwrap_err();
        assert!(time_err
            .value(py)
            .to_string()
            .starts_with("GeoMet selected valid time "));

        Ok(())
    })
    .unwrap();
}
