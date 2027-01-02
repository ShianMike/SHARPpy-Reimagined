use super::*;
use futures_util::FutureExt;

impl Router {
    fn select(
        &self,
        request: &Request,
        now: f64,
        probe: impl Fn(&[Source]) -> Vec<Option<Probe>>,
    ) -> Option<usize> {
        self.select_async(request, now, |sources| std::future::ready(probe(sources)))
            .now_or_never()
            .expect("the fixture probes are synchronous")
    }
}

#[test]
fn unmeasured_mirrors_do_not_look_faster_because_they_lack_completion_samples() {
    let sources = [
        Source {
            name: "known".into(),
            url: "https://measured-mirror.example/grib".into(),
        },
        Source {
            name: "unmeasured".into(),
            url: "https://unknown-mirror.example/grib".into(),
        },
    ];
    let probes = [
        Some(Probe {
            size: 1024 * 1024,
            elapsed: 0.1,
        }),
        Some(Probe {
            size: 1024 * 1024,
            elapsed: 0.2,
        }),
    ];
    for _ in 0..2 {
        sharpmod_weather::transfer_policy::shared().observe(
            &sources[0].url,
            1024 * 1024,
            std::time::Duration::from_secs(2),
            1,
        );
    }
    assert_eq!(choose(&sources, &probes, None), Some(0));
    for _ in 0..2 {
        sharpmod_weather::transfer_policy::shared().observe(
            &sources[1].url,
            1024 * 1024,
            std::time::Duration::from_millis(200),
            1,
        );
    }
    assert_eq!(choose(&sources, &probes, None), Some(1));
}
use std::cell::RefCell;

#[test]
fn cached_probe_winner_can_change_when_real_transfer_history_is_better() {
    let router = Router::default();
    let mut request = request("observed");
    request.sources[0].url = "https://left-transfer.example/observed".into();
    request.sources[1].url = "https://right-transfer.example/observed".into();
    request.reference = Some(request.sources[0].url.clone());
    let size = 8 * 1024 * 1024;
    assert_eq!(
        router.select(&request, 0., |_| vec![
            sample(size, 0.1),
            sample(size, 0.2),
            None
        ]),
        Some(0)
    );
    let policy = sharpmod_weather::transfer_policy::shared();
    for _ in 0..2 {
        policy.observe(
            &request.sources[0].url,
            size,
            std::time::Duration::from_secs(5),
            4,
        );
        policy.observe(
            &request.sources[1].url,
            size,
            std::time::Duration::from_secs(1),
            4,
        );
    }
    assert_eq!(
        router.select(&request, 1., |sources| vec![
            sample(size, 0.1);
            sources.len()
        ]),
        Some(1)
    );
}

fn request(object: &str) -> Request {
    Request {
        model: "hrrr".into(),
        product: "prs".into(),
        sources: ["aws", "google", "azure"]
            .map(|name| Source {
                name: name.into(),
                url: format!("https://{name}/{object}"),
            })
            .into(),
        reference: Some(format!("https://aws/{object}")),
        ttl: 10.,
    }
}

fn sample(size: u64, elapsed: f64) -> Option<Probe> {
    Some(Probe { size, elapsed })
}

#[test]
fn reference_size_excludes_a_faster_different_object_and_name_breaks_ties() {
    let request = request("a");
    assert_eq!(
        choose(
            &request.sources,
            &[sample(100, 0.4), sample(100, 0.2), sample(200, 0.1)],
            request.reference.as_deref()
        ),
        Some(1)
    );
    assert_eq!(
        choose(
            &request.sources,
            &[sample(100, 0.2); 3],
            request.reference.as_deref()
        ),
        Some(0)
    );
    assert_eq!(
        choose(
            &request.sources,
            &[None, None, None],
            Some(&request.sources[1].url)
        ),
        None
    );
}

#[test]
fn an_unavailable_reference_uses_the_modal_positive_size_then_the_larger_tie() {
    let request = request("a");
    assert_eq!(
        choose(
            &request.sources,
            &[None, sample(100, 0.2), sample(200, 0.3)],
            request.reference.as_deref()
        ),
        Some(2)
    );
    assert_eq!(
        choose(
            &request.sources,
            &[sample(0, 0.01), sample(100, 0.2), sample(100, 0.3)],
            None
        ),
        Some(1)
    );
    assert_eq!(
        choose(&request.sources, &[sample(0, 0.01), None, None], None),
        None
    );
}

#[test]
fn a_cached_mirror_is_revalidated_and_changed_sizes_or_failures_force_a_complete_race() {
    let router = Router::default();
    let mut request = request("a");
    let calls = RefCell::new(Vec::new());
    let probe = |sources: &[Source]| {
        calls.borrow_mut().push(sources.len());
        sources
            .iter()
            .map(|source| sample(100, if source.name == "aws" { 0.1 } else { 0.2 }))
            .collect()
    };
    assert_eq!(router.select(&request, 0., probe), Some(0));
    request.sources.reverse();
    assert_eq!(router.select(&request, 1., probe), Some(2));
    assert_eq!(*calls.borrow(), vec![3, 1]);
    request.reference = Some("https://google/a".into());
    let changed = |sources: &[Source]| {
        calls.borrow_mut().push(sources.len());
        sources
            .iter()
            .map(|source| sample(if source.name == "aws" { 200 } else { 100 }, 0.2))
            .collect()
    };
    assert_eq!(router.select(&request, 2., changed), Some(0));
    let failed = |sources: &[Source]| {
        calls.borrow_mut().push(sources.len());
        sources
            .iter()
            .map(|source| {
                (source.name != "azure").then_some(Probe {
                    size: 100,
                    elapsed: 0.2,
                })
            })
            .collect()
    };
    assert_eq!(router.select(&request, 3., failed), Some(2));
    assert_eq!(*calls.borrow(), vec![3, 1, 3, 1, 3]);
}

#[test]
fn changing_the_effective_reference_rechecks_mirror_sizes() {
    for explicit in [false, true] {
        let router = Router::default();
        let mut req = request("sizes");
        req.reference = None;
        let probe = |sources: &[Source]| {
            sources
                .iter()
                .map(|s| sample(if s.name == "aws" { 100 } else { 200 }, 0.1))
                .collect()
        };
        assert_eq!(router.select(&req, 0., probe), Some(0));
        if explicit {
            req.reference = Some(req.sources[1].url.clone());
        } else {
            req.sources.reverse();
        }
        let chosen = router.select(&req, 1., probe).unwrap();
        assert_ne!(req.sources[chosen].name, "aws");
    }
}

#[test]
fn cache_identity_includes_model_product_and_all_exact_urls_and_expires_at_ttl() {
    let router = Router::default();
    let mut request = request("a");
    let calls = RefCell::new(Vec::new());
    let probe = |sources: &[Source]| {
        calls.borrow_mut().push(sources.len());
        vec![sample(100, 0.1); sources.len()]
    };
    router.select(&request, 0., probe);
    router.select(&request, 1., probe);
    router.select(&request, 10., probe);
    request.model = "gefs".into();
    router.select(&request, 11., probe);
    request.product = "atmos.5".into();
    router.select(&request, 12., probe);
    request.sources[2].url.push_str("-new-object");
    router.select(&request, 13., probe);
    assert_eq!(*calls.borrow(), vec![3, 1, 3, 3, 3, 3]);
}

#[test]
fn unsuccessful_probes_fall_back_then_are_retried_without_caching_false_success() {
    let router = Router::default();
    let request = request("a");
    assert_eq!(
        router.select(&request, 0., |sources| vec![None; sources.len()]),
        None
    );
    let counts = RefCell::new(Vec::new());
    router.select(&request, 1., |sources| {
        counts.borrow_mut().push(sources.len());
        vec![None; sources.len()]
    });
    assert_eq!(*counts.borrow(), vec![3]);
    assert!(router.cache.lock().unwrap().is_empty());
    let mut outside = request;
    outside.reference = Some("https://nomads/original".into());
    assert_eq!(
        router.select(&outside, 2., |sources| vec![None; sources.len()]),
        None
    );
}

#[test]
fn cache_stays_bounded_and_removes_the_earliest_expiry() {
    let router = Router::default();
    for index in 0..257 {
        let mut request = request(&index.to_string());
        request.ttl = if index == 0 { 1. } else { 10. };
        router.select(&request, 0., |sources| {
            vec![sample(100, 0.1); sources.len()]
        });
    }
    let cache = router.cache.lock().unwrap();
    assert_eq!(cache.len(), 256);
    assert!(cache.values().all(|value| value.expires == 10.));
}
