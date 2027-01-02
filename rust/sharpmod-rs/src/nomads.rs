//! NOAA PNS 26-81 announces parallel operation, not a cutover date. Keep the
//! active origin until the new data and filter endpoints are commissioned.
use std::sync::LazyLock;

const NCEP: &str = "https://nomads.ncep.noaa.gov";
const HPC: &str = "https://nomads.hpc.noaa.gov";

fn select_origin(host: &str) -> &'static str {
    if host.trim().eq_ignore_ascii_case("nomads.hpc.noaa.gov") {
        HPC
    } else {
        NCEP
    }
}

// A single process must keep inventories, range reads and provenance together.
pub(crate) static ORIGIN: LazyLock<&str> =
    LazyLock::new(|| select_origin(&std::env::var("SHARPMOD_NOMADS_HOST").unwrap_or_default()));

/// oxidize-nwp supplies absolute URLs for both the object and its index.
pub(crate) fn route_catalog_url(url: &mut String, origin: &str) {
    for host in [NCEP, HPC] {
        if url
            .strip_prefix(host)
            .is_some_and(|path| path.starts_with('/'))
        {
            if host != origin {
                url.replace_range(..host.len(), origin);
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_announced_cloud_host_can_override_the_operational_default() {
        assert_eq!(select_origin("NOMADS.HPC.NOAA.GOV"), HPC);
        for invalid in [
            "",
            "nomads.ncep.noaa.gov",
            "nomads.hpc.noaa.gov.evil",
            "localhost:8000",
        ] {
            assert_eq!(select_origin(invalid), NCEP);
        }
    }

    #[test]
    fn both_origins_preserve_the_exact_grib_and_index_paths() {
        for path in [
            "/pub/data/nccf/com/refs/file.grib2",
            "/a%20b.grib2.idx?x=1&y=2",
        ] {
            let mut url = format!("{NCEP}{path}");
            route_catalog_url(&mut url, HPC);
            assert_eq!(url, format!("{HPC}{path}"));
            route_catalog_url(&mut url, NCEP);
            assert_eq!(url, format!("{NCEP}{path}"));
        }
        for other in [
            "https://nomads.ncep.noaa.gov.example/pub",
            "https://example.com/https://nomads.ncep.noaa.gov/",
        ] {
            let mut url = other.to_string();
            route_catalog_url(&mut url, HPC);
            assert_eq!(url, other);
        }
    }

    #[test]
    fn direct_model_maps_use_the_same_origin_and_keep_their_file_layout() {
        use pyo3::{prelude::*, types::PyDateTime};

        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let maps = py.import("sharpmod.providers.hrrr_field")?;
            let run = PyDateTime::new(py, 2026, 10, 27, 6, 0, 0, 0, None)?;
            for (model, source, path) in [
                (
                    "aigfs",
                    "prs",
                    "aigfs/prod/aigfs.20261027/06/model/atmos/grib2/aigfs.t06z.pres.f012.grib2",
                ),
                (
                    "aigfs",
                    "sfc",
                    "aigfs/prod/aigfs.20261027/06/model/atmos/grib2/aigfs.t06z.sfc.f012.grib2",
                ),
                (
                    "hrw-fv3",
                    "sfc",
                    "hiresw/prod/hiresw.20261027/hiresw.t06z.fv3_5km.f12.conus.grib2",
                ),
                (
                    "hrw-wrf-nssl",
                    "sfc",
                    "hiresw/prod/hiresw.20261027/hiresw.t06z.arw_5km.f12.conusmem2.grib2",
                ),
            ] {
                let url: String = maps
                    .call_method1("grib_url", (&run, 12, source, model))?
                    .extract()?;
                assert_eq!(url, format!("{}/pub/data/nccf/com/{path}", *ORIGIN));
            }
            Ok(())
        })
        .unwrap();
    }
}
