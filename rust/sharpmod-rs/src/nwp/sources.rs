//! Map SHARPpy's sounding products to the indexed oxidize-nwp catalog.

use crate::model_sources::{Probe, Request, Router, Source as Mirror};
use chrono::{DateTime, Timelike, Utc};
use oxidize_nwp::{Query, Source};
use sharpmod_weather::model_http::ModelClient;
use std::{
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

// SHARPpy's hiresw key refers to the archived CONUS members, not the
// still-active Guam grids in the oxidize-nwp hiresw catalog.
fn last_run(model: &str) -> Option<DateTime<Utc>> {
    match model {
        "nam" => {
            oxidize_nwp::model("nam")
                .expect("built-in NAM catalog")
                .last_run
        }
        "hiresw" => chrono::TimeZone::with_ymd_and_hms(&Utc, 2026, 11, 3, 0, 0, 0).single(),
        _ => None,
    }
}

/// Return the latest scheduled instant and the cutoff for automatic downloads.
/// A newly initialized run can still be publishing. Count that delay from
/// the current time, not from the final initialization of a retired model.
#[pyo3::pyfunction]
pub(super) fn nwp_run_window(
    model: &str,
    now: DateTime<Utc>,
    cycles_per_day: usize,
) -> (DateTime<Utc>, DateTime<Utc>) {
    // Match the catalog's estimates, including the split 0.1-degree IFS files.
    let lag = match model {
        "ifs-01" => 10,
        _ if cycles_per_day >= 8 => 2,
        _ => 5,
    };
    let latest = last_run(model).map_or(now, |last| now.min(last));
    (latest, latest.min(now - chrono::Duration::hours(lag)))
}

fn archive_notice(model: &str, run: DateTime<Utc>) -> Option<String> {
    let last = last_run(model).filter(|last| run > *last)?;
    let label = if model == "nam" {
        "NAM"
    } else {
        "CONUS HiResW"
    };
    Some(format!(
        "{label} is archived. Its final run was {}.",
        last.format("%Y-%m-%d %HZ")
    ))
}

/// Report a known archive boundary separately from an inconclusive probe.
#[pyo3::pyfunction]
pub(super) fn nwp_probe_failure(model: &str, run: DateTime<Utc>) -> (&'static str, String) {
    match archive_notice(model, run) {
        Some(message) => ("unavailable", message),
        None => (
            "unknown",
            "Provider check failed; availability could not be confirmed.".into(),
        ),
    }
}

/// Hold the nearest published valid time fixed when stepping back a run.
#[pyo3::pyfunction]
pub(super) fn ifs_cycle_candidates(valid: DateTime<Utc>) -> Vec<(DateTime<Utc>, u16)> {
    let cycle = crate::render_and_cache_rules::nearest_cycle_hour_core(valid.hour().into());
    let run = valid
        .date_naive()
        .and_hms_opt(cycle as u32, 0, 0)
        .unwrap()
        .and_utc();
    let lead = ((valid - run).num_seconds() + 5400) / 10800 * 3;
    (0..8)
        .filter_map(|i| {
            let earlier = run.checked_sub_signed(chrono::Duration::hours(6 * i))?;
            Some((earlier, (lead + 6 * i) as u16))
        })
        .collect()
}

pub(super) fn resolve(
    model: &str,
    product: &str,
    run: DateTime<Utc>,
    hour: u16,
    member: &str,
    surface: bool,
) -> Result<Vec<Source>, String> {
    let product = match (model, surface) {
        ("ifs-01", true) => "oper-sfc",
        ("cfs", true) => "flx",
        _ => product,
    };
    if let Some(message) = archive_notice(model, run) {
        return Err(message);
    }
    if model == "hiresw" {
        let archived = match (product, member) {
            ("arw_5km", "" | "1") => "hiresw_conusarw",
            ("arw_5km", "2") => "hiresw_conusnssl",
            ("fv3_5km", "") => "hiresw_conusfv3",
            _ => return Err("Unknown CONUS HiResW archive member".into()),
        };
        return Query::new("href-members", run, hour)
            .product(archived)
            .resolve()
            .map_err(|e| e.to_string());
    }
    let mut sources = Query::new(model, run, hour)
        .product(product)
        .member(member)
        .resolve()
        .map_err(|e| e.to_string())?;
    for source in &mut sources {
        if source.name == "nomads" {
            crate::nomads::route_catalog_url(&mut source.url, &crate::nomads::ORIGIN);
            if let Some(index) = &mut source.index {
                crate::nomads::route_catalog_url(index, &crate::nomads::ORIGIN);
            }
        }
    }
    Ok(sources)
}

/// Race eligible mirrors before parsing an inventory. Once a file and its
/// index have passed validation, all byte ranges must use that exact URL.
pub(super) async fn prioritize(model: &str, product: &str, candidates: &mut [Source]) {
    let flag = std::env::var("SHARPMOD_PROVIDER_RACING").unwrap_or_default();
    if matches!(
        flag.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "no" | "off"
    ) {
        return;
    }
    let sources: Vec<_> = candidates
        .iter()
        .filter(|s| matches!(s.name.as_str(), "aws" | "google" | "azure" | "ecmwf"))
        .map(|s| Mirror {
            name: s.name.clone(),
            url: s.url.clone(),
        })
        .collect();
    if sources.len() < 2 {
        return;
    }
    let request = Request {
        model: model.into(),
        product: product.into(),
        reference: Some(sources[0].url.clone()),
        sources,
        ttl: 6. * 3600.,
    };
    static ROUTER: OnceLock<Router> = OnceLock::new();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let preferred = ROUTER
        .get_or_init(Router::default)
        .select_async(&request, now, |sources| {
            let urls = sources.iter().map(|source| source.url.clone()).collect();
            async move {
                ModelClient::probe_sources(urls)
                    .await
                    .into_iter()
                    .map(|result| result.map(|(size, elapsed)| Probe { size, elapsed }))
                    .collect()
            }
        })
        .await;
    if let Some(index) = preferred {
        let url = &request.sources[index].url;
        if let Some(pos) = candidates.iter().position(|s| &s.url == url) {
            candidates[..=pos].rotate_right(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_run_search_stops_at_each_archive_boundary() {
        let now = "2026-12-26T00:00:00Z".parse().unwrap();
        let early = "2026-11-02T23:30:00Z".parse().unwrap();
        for (model, end) in [
            ("nam", "2026-11-03T06:00:00Z"),
            ("hiresw", "2026-11-03T00:00:00Z"),
        ] {
            let last = end.parse::<DateTime<Utc>>().unwrap();
            assert_eq!(nwp_run_window(model, now, 4), (last, last));
            assert_eq!(nwp_run_window(model, last, 4).0, last);
            assert_eq!(nwp_run_window(model, early, 4).0, early);
            assert_eq!(nwp_probe_failure(model, last).0, "unknown");
            let (state, reason) = nwp_probe_failure(model, now);
            assert_eq!(state, "unavailable");
            assert!(reason.contains(&last.format("%Y-%m-%d %HZ").to_string()));
        }
        for active in ["hrrr", "gfs", "rrfs", "gefs", "ifs-01", "openmeteo", "eccc"] {
            assert_eq!(nwp_run_window(active, now, 4).0, now);
            assert_eq!(nwp_probe_failure(active, now).0, "unknown");
        }
    }

    #[test]
    fn automatic_downloads_wait_for_publication_without_hiding_newer_cycles() {
        let now = "2026-12-26T03:00:00Z".parse().unwrap();
        for (model, cycles, cutoff) in [
            ("gfs", 4, "2026-12-25T22:00:00Z"),
            ("gefs", 4, "2026-12-25T22:00:00Z"),
            ("hrrr", 24, "2026-12-26T01:00:00Z"),
            ("ifs-01", 4, "2026-12-25T17:00:00Z"),
        ] {
            assert_eq!(
                nwp_run_window(model, now, cycles),
                (now, cutoff.parse().unwrap())
            );
        }
    }

    #[test]
    fn ifs_lookback_preserves_the_selected_valid_time_across_midnight() {
        let runs = ifs_cycle_candidates("2026-10-26T01:45:00Z".parse().unwrap());
        assert_eq!(runs.len(), 8);
        assert_eq!(runs[0].1, 3);
        assert_eq!(runs[1].1, 9);
        let selected: DateTime<Utc> = "2026-10-26T03:00:00Z".parse().unwrap();
        for (run, lead) in runs {
            assert_eq!(run + chrono::Duration::hours(lead.into()), selected);
        }
    }

    #[test]
    fn conus_hiresw_resolves_only_archived_href_members() {
        let last = "2026-11-03T00:00:00Z".parse().unwrap();
        for (product, member, expected) in [
            ("arw_5km", "", "hiresw_conusarw"),
            ("arw_5km", "2", "hiresw_conusnssl"),
            ("fv3_5km", "", "hiresw_conusfv3"),
        ] {
            let src = resolve("hiresw", product, last, 6, member, false).unwrap();
            assert_eq!(src.len(), 1);
            assert!(src[0]
                .url
                .ends_with(&format!("/{expected}_2026110300f006.grib2")));
            assert!(src[0].index.is_none());
            let retired = "2026-11-03T12:00:00Z".parse().unwrap();
            assert!(resolve("hiresw", product, retired, 6, member, false).is_err());
        }
        assert!(resolve("hiresw", "arw_5km", last, 6, "3", false).is_err());
    }

    #[test]
    fn sounding_urls_preserve_products_members_and_companions() {
        let run = "2026-10-26T12:00:00Z".parse().unwrap();
        for (model, product, member, surface, suffix) in [
            ("gfs", "pgrb2.0p25", "", false, "gfs.t12z.pgrb2.0p25.f012"),
            ("hrrr", "prs", "", false, "hrrr.t12z.wrfprsf12.grib2"),
            (
                "rap",
                "awp130pgrb",
                "",
                false,
                "rap.t12z.awp130pgrbf12.grib2",
            ),
            ("nam", "awphys", "", false, "nam.t12z.awphys12.tm00.grib2"),
            (
                "nam",
                "conusnest.hires",
                "",
                false,
                "nam.t12z.conusnest.hiresf12.tm00.grib2",
            ),
            (
                "gefs",
                "atmos.5",
                "c00",
                false,
                "gec00.t12z.pgrb2a.0p50.f012",
            ),
            (
                "gefs",
                "atmos.5",
                "p07",
                false,
                "gep07.t12z.pgrb2a.0p50.f012",
            ),
            (
                "cfs",
                "pgb",
                "3",
                false,
                "pgbf2026102700.03.2026102612.grb2",
            ),
            ("cfs", "pgb", "3", true, "flxf2026102700.03.2026102612.grb2"),
            (
                "ifs",
                "oper",
                "",
                false,
                "ifs/0p25/oper/20261026120000-12h-oper-fc.grib2",
            ),
            (
                "ifs-01",
                "oper-pl",
                "",
                false,
                "ifs/0p1/oper/20261026120000-12h-oper-fc-pl.grib2",
            ),
            (
                "ifs-01",
                "oper-pl",
                "",
                true,
                "ifs/0p1/oper/20261026120000-12h-oper-fc-sfc.grib2",
            ),
            (
                "aifs",
                "oper",
                "",
                false,
                "aifs-single/0p25/oper/20261026120000-12h-oper-fc.grib2",
            ),
        ] {
            let sources = resolve(model, product, run, 12, member, surface).unwrap();
            let ecmwf = matches!(model, "ifs" | "ifs-01" | "aifs");
            assert_eq!(
                sources.iter().any(|s| s.name == "nomads"),
                !ecmwf && model != "nam",
                "{model}"
            );
            for source in sources {
                if source.name == "nomads" {
                    assert!(source.url.starts_with(*crate::nomads::ORIGIN));
                }
                assert!(source.url.ends_with(suffix), "{}", source.url);
                let index = if ecmwf {
                    source.url.replace(".grib2", ".index")
                } else {
                    format!("{}.idx", source.url)
                };
                assert_eq!(source.index.unwrap(), index);
            }
        }
        assert!(resolve("gefs", "atmos.5", run, 12, "p31", false).is_err());
        let last = "2026-11-03T06:00:00Z".parse().unwrap();
        let retired = "2026-11-03T12:00:00Z".parse().unwrap();
        for product in ["conusnest.hires", "awphys"] {
            assert!(resolve("nam", product, last, 12, "", false).is_ok());
            assert!(resolve("nam", product, retired, 0, "", false).is_err());
        }
    }
}
