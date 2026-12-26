use super::*;
use crate::model_map_fields::fixtures::Server;
use std::sync::atomic::Ordering;

/// Pressure levels straddle a high terrain point. A 2 m temperature is needed,
/// but another temperature at 80 m must not be included in the subset.
fn forecast_fixture(py: Python<'_>) -> PyResult<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let helpers = py.import("sharpmod.tests.test_grib_backend_equivalence")?;
    let codes = helpers.call_method0("load_eccodes")?;
    let stream = py.import("io")?.call_method0("BytesIO")?;
    let mut offsets = Vec::new();
    for level in [850, 825] {
        for (var, short, value) in [
            ("HGT", "gh", if level == 850 { 1500. } else { 1793.8 }),
            ("TMP", "t", 293.15),
            ("RH", "r", 50.),
            ("UGRD", "u", 3.),
            ("VGRD", "v", 4.),
            ("ABSV", "absv", 0.0001),
        ] {
            offsets.push((
                stream.call_method0("tell")?.extract::<usize>()?,
                format!("{var}:{level} mb"),
            ));
            helpers.call_method1("_write_message", (&codes, &stream, short, level, value))?;
        }
    }
    for (field, short, level, value) in [
        ("TMP:80 m above ground", "t", 80, 210.),
        ("PRES:surface", "sp", 0, 84060.),
        ("HGT:surface", "orog", 0, 1655.),
        ("TMP:2 m above ground", "2t", 2, 298.15),
        ("DPT:2 m above ground", "2d", 2, 288.15),
        ("UGRD:10 m above ground", "10u", 10, 5.),
        ("VGRD:10 m above ground", "10v", 10, 0.),
    ] {
        offsets.push((stream.call_method0("tell")?.extract()?, field.into()));
        let kind = if level == 0 {
            "surface"
        } else {
            "heightAboveGround"
        };
        helpers.call_method1(
            "_write_surface_message",
            (&codes, &stream, short, kind, level, value),
        )?;
    }
    let data: Vec<u8> = stream.call_method0("getvalue")?.extract()?;
    let mut index = String::new();
    let mut expected = Vec::new();
    for (i, (start, field)) in offsets.iter().enumerate() {
        index.push_str(&format!("{}:{start}:d=2026102612:{field}:anl:\n", i + 1));
        if field != "TMP:80 m above ground" {
            let end = offsets.get(i + 1).map_or(data.len(), |next| next.0);
            expected.extend_from_slice(&data[*start..end]);
        }
    }
    Ok((data, index.into_bytes(), expected))
}

#[test]
fn refs_reuses_the_configured_subset_and_records_the_hit() -> PyResult<()> {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| {
        let api = py.import("sharpmod.tools.model_extract")?;
        let temp = py.import("tempfile")?.call_method0("TemporaryDirectory")?;
        let root: PathBuf = temp.getattr("name")?.extract()?;
        let subsets = root.join("subsets");
        let grib = subsets.join("refs-m2-2026102612-f012-verified-surface.grib2");
        let output = root.join("point.npz");
        std::fs::create_dir(&subsets)?;
        std::fs::write(&grib, forecast_fixture(py)?.2)?;
        py.import("sharpmod_rs")?.call_method1(
            "rrfs_write_provenance",
            (
                &grib,
                ["HGT", "TMP", "RH", "UGRD", "VGRD", "PRES", "DPT"],
                "https://example.test/pressure;https://example.test/surface",
                ["HGT", "TMP", "RH", "UGRD", "VGRD"],
            ),
        )?;
        let options = PyDict::new(py);
        options.set_item("out_path", &output)?;
        options.set_item("run_time", "2026-10-26 12:00")?;
        options.set_item("fxx", 12)?;
        let patch = py.import("unittest.mock")?.getattr("patch")?;
        let mocks = py.import("contextlib")?.call_method0("ExitStack")?;
        let mock = |name: &str| mocks.call_method1("enter_context", (patch.call1((name,))?,));
        mock("sharpmod.models.model_disk_cache.default_model_cache_root")?
            .setattr("return_value", &root)?;
        // The tiny GRIB fixture has a synthetic grid outside CONUS.
        mock("sharpmod.tools.model_extract.point_in_domain")?.setattr("return_value", true)?;
        let fetch = mock("sharpmod.providers.rrfs_nomads.fetch_pair")?;
        let result = api
            .getattr("extract")?
            .call(("refs-m2", 10.9, 101.1), Some(&options));
        mocks.call_method0("close")?;
        result?;
        fetch.call_method0("assert_not_called")?;
        let meta: serde_json::Value =
            serde_json::from_slice(&std::fs::read(output.with_extension("json"))?).unwrap();
        assert_eq!(meta["cache_hit"], true);
        assert_eq!(meta["member"], "2");
        assert_eq!(meta["surface_merged"], true);
        assert_eq!(nwp_subset_directory(py, Some(root.clone()))?, root);
        temp.call_method0("cleanup")?;
        Ok(())
    })
}

#[test]
fn failed_subset_open_does_not_make_a_probe_available() -> PyResult<()> {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| {
        let api = py.import("sharpmod.tools.model_extract")?;
        let patch = py.import("unittest.mock")?.getattr("patch")?;
        let mocks = py.import("contextlib")?.call_method0("ExitStack")?;
        let source = mocks.call_method1(
            "enter_context",
            (patch.call1(("sharpmod.tools.model_extract.NwpSource",))?,),
        )?;
        let inventory = PyDict::new(py);
        inventory.set_item("search_this", [":TMP:850 mb:"])?;
        source
            .getattr("return_value")?
            .getattr("inventory")?
            .setattr("return_value", inventory)?;
        let retrieve = mocks.call_method1(
            "enter_context",
            (patch.call1(("sharpmod.tools.model_extract._retrieve_dataset",))?,),
        )?;
        retrieve.setattr(
            "side_effect",
            PyValueError::new_err("invalid subset").value(py),
        )?;
        let options = PyDict::new(py);
        options.set_item("open_subset", true)?;
        let result = api.getattr("probe")?.call(("gfs",), Some(&options));
        mocks.call_method0("close")?;
        let result = result?;
        assert_eq!(
            result.get_item("error")?.extract::<String>()?,
            "ValueError: invalid subset"
        );
        assert!(!result.get_item("subset_opened")?.is_truthy()?);
        assert!(!result.get_item("available")?.is_truthy()?);
        Ok(())
    })
}

#[test]
fn archive_probe_accepts_nssl_without_assuming_a_remote_index() -> PyResult<()> {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    let (data, _, _) = Python::attach(forecast_fixture)?;
    let server = Server::start(data, Vec::new());
    let mut sources = [Source::new("nssl", format!("{}/forecast", server.url))];
    let budget = NwpProbeBudget::new(Some(5.), Some(15.))?;
    let found = crate::weather::runtime()?.block_on(budget.locate(&mut sources, None, None))?;
    assert_eq!(found.source.url, sources[0].url);
    assert!(found.inventory.fields.is_empty());
    Python::attach(|py| {
        let status = PyDict::new(py);
        let source = NwpSource {
            model: "hiresw".into(),
            grib: found.source.url,
            nomads_url: None,
            inventory: found.inventory,
            save_dir: None,
            supplement: payload::Supplement::Href(found.archive_bytes.unwrap()),
        };
        source.describe_archive(&status)?;
        assert!(status
            .get_item("surface_contract_complete")?
            .unwrap()
            .is_none());
        assert!(
            status
                .get_item("archive_bytes")?
                .unwrap()
                .extract::<usize>()?
                > 0
        );
        Ok::<_, PyErr>(())
    })?;
    Ok(())
}

#[test]
fn malformed_mirror_falls_back_and_only_selected_messages_are_transferred() -> PyResult<()> {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    let (data, index, expected) = Python::attach(forecast_fixture)?;
    let bad = Server::start(
        data.clone(),
        b"1:9999:d=2026102612:TMP:850 mb:anl:\n".to_vec(),
    );
    let good = Server::start(data, index);
    let mut candidates = vec![
        Source::new("stale", format!("{}/forecast", bad.url)).idx(),
        Source::new("current", format!("{}/forecast", good.url)).idx(),
    ];
    let budget = NwpProbeBudget::new(Some(5.), Some(15.))?;
    let indexed =
        crate::weather::runtime()?.block_on(budget.locate(&mut candidates, None, None))?;
    assert!(bad.requests.load(Ordering::Relaxed) >= 2);
    assert_eq!(indexed.source.name, "current");
    Python::attach(|py| {
        let api = py.import("sharpmod.tools.model_extract")?;
        let config = api.call_method1("get_config", ("gfs",))?;
        let temp = py.import("tempfile")?.call_method0("TemporaryDirectory")?;
        let source = Py::new(
            py,
            NwpSource {
                model: "gfs".into(),
                grib: indexed.source.url,
                nomads_url: None,
                inventory: indexed.inventory,
                supplement: payload::Supplement::None,
                save_dir: Some(temp.getattr("name")?.extract()?),
            },
        )?;
        let plan = api.call_method1("_planned_model_search", (source.bind(py), &config))?;
        assert!(plan.get_item(1)?.is_truthy()?);
        let inventory = plan.get_item(2)?;
        assert!(api
            .call_method1("_inventory_has_surface_contract", (&inventory,))?
            .is_truthy()?);
        let options = PyDict::new(py);
        options.set_item("inventory", inventory)?;
        options.set_item("max_gap", 0)?;
        options.set_item("max_overhead_ratio", 0.)?;
        let result = api
            .getattr("download_indexed_subset")?
            .call((source.bind(py), plan.get_item(0)?), Some(&options))?;
        let (file, bytes): (PathBuf, usize) = result.extract()?;
        assert_eq!(bytes, expected.len());
        assert_eq!(std::fs::read(&file)?, expected);

        // Decode the actual downloaded file and verify the exported profile.
        let output = temp
            .getattr("name")?
            .extract::<PathBuf>()?
            .join("profile.npz");
        let dataset = api.call_method1("_LocalGribDataset", (file,))?;
        let options = PyDict::new(py);
        options.set_item("dataset", &dataset)?;
        options.set_item("out_path", &output)?;
        options.set_item("run_time", "2026-10-26 12:00")?;
        options.set_item("source_grib", source.getattr(py, "grib")?)?;
        options.set_item("source_fields", plan.get_item(1)?)?;
        let extracted = api
            .getattr("extract")?
            .call(("gfs", 10.9, 101.1), Some(&options));
        dataset.call_method0("close")?;
        extracted?;
        let metadata: serde_json::Value =
            serde_json::from_slice(&std::fs::read(output.with_extension("json"))?).unwrap();
        assert_eq!(metadata["nwp_model"], "gfs");
        assert_eq!(metadata["source_grib"], format!("{}/forecast", good.url));
        assert_eq!(metadata["surface_merged"], true);
        assert_eq!(metadata["below_ground_levels_removed"], 1);
        assert_eq!(metadata["qc_valid"], true);
        let profile = py.import("numpy")?.call_method1("load", (output,))?;
        let pressure: Vec<f64> = profile
            .get_item("pres")?
            .call_method0("tolist")?
            .extract()?;
        profile.call_method0("close")?;
        assert_eq!(pressure, [840.6, 825.0]);
        temp.call_method0("cleanup")?;
        Ok(())
    })
}

#[test]
fn expired_or_cancelled_probes_never_start_requests() -> PyResult<()> {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    let runtime = crate::weather::runtime()?;
    let expired = NwpProbeBudget {
        timeout: Duration::from_secs(5),
        deadline: Some(Instant::now()),
    };
    let timed_out = runtime
        .block_on(expired.locate(&mut [], None, None))
        .err()
        .unwrap();
    #[pyfunction]
    fn stop() -> bool {
        true
    }
    Python::attach(|py| {
        assert!(timed_out.is_instance_of::<PyTimeoutError>(py));
        let cancel = wrap_pyfunction!(stop, py)?.into_any().unbind();
        let budget = NwpProbeBudget::new(None, None)?;
        let failure = py
            .detach(|| runtime.block_on(budget.locate(&mut [], None, Some(&cancel))))
            .err()
            .unwrap();
        let cancelled = py
            .import("sharpmod.models.model_transport")?
            .getattr("DownloadCancelled")?;
        assert!(failure.is_instance(py, &cancelled));
        Ok(())
    })
}

#[test]
fn cancellation_interrupts_an_unresponsive_mirror_race() -> PyResult<()> {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    // Keep both HTTP connections pending without serving any response.
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?;
    let mut candidates =
        ["aws", "google"].map(|name| Source::new(name, format!("http://{address}/{name}")).idx());
    #[pyfunction]
    fn after_start() -> bool {
        static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        STARTED.swap(true, Ordering::Relaxed)
    }
    let budget = NwpProbeBudget::new(Some(5.), Some(2.))?;
    let runtime = crate::weather::runtime()?;
    Python::attach(|py| {
        let cancel = wrap_pyfunction!(after_start, py)?.into_any().unbind();
        let started = Instant::now();
        let result = py.detach(|| {
            runtime.block_on(budget.locate(
                &mut candidates,
                Some(("gfs", "pgrb2.0p25")),
                Some(&cancel),
            ))
        });
        let cancelled = py
            .import("sharpmod.models.model_transport")?
            .getattr("DownloadCancelled")?;
        assert!(result.err().unwrap().is_instance(py, &cancelled));
        assert!(started.elapsed() < Duration::from_secs(2));
        Ok(())
    })
}

#[test]
fn indexed_sounding_catalog_resolves_through_its_last_hour() -> PyResult<()> {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| {
        let api = py.import("sharpmod.tools.model_extract")?;
        let run = "2026-10-26T12:00:00Z".parse().unwrap();
        for config in api.call_method0("available_models")?.try_iter()? {
            let config = config?;
            let key = config.getattr("key")?;
            if api.getattr("POINT_PROVIDER_KEYS")?.contains(&key)?
                || api.getattr("DIRECT_GRIB_KEYS")?.contains(&key)?
            {
                continue;
            }
            let model: String = config.getattr("nwp_model")?.extract()?;
            let product: String = config.getattr("product")?.extract()?;
            let hours: Vec<u16> = config.getattr("fxx_values")?.extract()?;
            for hour in [hours[0], *hours.last().unwrap()] {
                let sources = sources::resolve(&model, &product, run, hour, "", false);
                if model == "hiresw" {
                    assert_eq!(sources.unwrap()[0].name, "nssl");
                    continue;
                }
                let sources = sources.unwrap_or_else(|err| panic!("{key} F{hour:03}: {err}"));
                assert!(!sources.is_empty() && sources.iter().all(|s| s.index.is_some()));
            }
        }
        Ok(())
    })
}
