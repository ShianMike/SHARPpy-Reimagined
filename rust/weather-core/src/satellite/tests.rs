use super::*;
use hdf5_reader::ByteOrder;
use std::sync::atomic::AtomicUsize;

#[test]
fn axis_lookup_preserves_ties_endpoints_and_irregular_spacing() {
    let up = axis_lookup(&[0., 1., 2., 100.]);
    let down = axis_lookup(&[100., 2., 1., 0.]);
    for (value, forward, reverse) in [
        (0., 0, 3),
        (1., 1, 2),
        (1.5, 1, 1),
        (2., 2, 1),
        (51., 2, 0),
        (51.0_f64.next_up(), 3, 0),
        (100., 3, 0),
    ] {
        assert_eq!(up(value), Some(forward));
        assert_eq!(down(value), Some(reverse));
    }
    for value in [-1., 101., f64::NAN, f64::INFINITY] {
        assert_eq!(up(value), None);
        assert_eq!(down(value), None);
    }
    let repeated = axis_lookup(&[0., 1., 1., 2.]);
    assert_eq!(repeated(1.), Some(1));
    assert_eq!(repeated(1.25), Some(2));
}

#[test]
fn packed_integer_samples_keep_sign_byte_order_and_fill_before_scaling() {
    use ByteOrder::{BigEndian, LittleEndian};
    use SampleKind::{I16, I8, U16, U8};
    for (kind, raw, expected) in [
        (U8, vec![254, 3], 254.),
        (I8, vec![254, 3], -2.),
        (U16(BigEndian), vec![255, 254, 0, 3], 65534.),
        (I16(BigEndian), vec![255, 254, 0, 3], -2.),
        (U16(LittleEndian), vec![254, 255, 3, 0], 65534.),
        (I16(LittleEndian), vec![254, 255, 3, 0], -2.),
    ] {
        let samples = Samples {
            raw,
            kind,
            fill: Some(3.),
            scale: 0.125,
            offset: -5.,
        };
        assert!(samples.value(1).is_nan());
        assert_eq!(samples.value(0), expected * 0.125 - 5.);
    }
}

#[test]
fn packed_float_samples_preserve_fill_tolerances_and_nonfinite_masks() {
    let single = Samples {
        raw: [1.0000005f32, 1.000002, f32::INFINITY]
            .into_iter()
            .flat_map(f32::to_be_bytes)
            .collect(),
        kind: SampleKind::F32(ByteOrder::BigEndian),
        fill: Some(1.),
        scale: 0.5,
        offset: 7.,
    };
    let double = Samples {
        raw: [1.0000000000005f64, 1.000000000002, f64::NEG_INFINITY]
            .into_iter()
            .flat_map(f64::to_le_bytes)
            .collect(),
        kind: SampleKind::F64(ByteOrder::LittleEndian),
        ..single
    };
    for samples in [&single, &double] {
        assert!(samples.value(0).is_nan());
        assert!(samples.value(2).is_nan());
    }
    assert_eq!(single.value(1), f64::from(1.000002_f32) * 0.5 + 7.);
    assert_eq!(double.value(1), 1.000000000002 * 0.5 + 7.);
}

#[test]
fn listing_and_dimensions_match_contract() {
    let key = "ABI-L2-CMIPC/2026/256/01/OR_ABI-L2-CMIPC-M6C13_G19_s20262560146120_e20262560148505_c20262560149001.nc";
    let ignored = key.replace("C13", "C02");
    let xml = format!("<ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Contents><Key>{key}</Key><Size>1234</Size></Contents><Contents><Key>{ignored}</Key><Size>1234</Size></Contents></ListBucketResult>");
    let got = parse_listing(xml.as_bytes(), "G19", "infrared").unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].scan_start, "2026-09-13T01:46:12Z");
    assert_eq!(
        render_dimensions(
            Bounds {
                west: -100.0,
                east: -99.0,
                south: 35.0,
                north: 36.0
            },
            2.0,
            MAX_OUTPUT_PIXELS
        ),
        (45, 55)
    );
    assert_eq!(
        choose_satellite(Bounds {
            west: -125.0,
            east: -115.0,
            south: 30.0,
            north: 40.0
        }),
        "G18"
    );
    assert_eq!(choose_satellite(FRAME_BOUNDS), "G19");
}

#[test]
fn axis_lookup_ratio_matches_exact_trig_across_boundaries() {
    let cases: &[(&str, Vec<f64>)] = &[
        (
            "goes_x_asc",
            (0..64)
                .map(|i| -0.148 + 0.213 * (i as f64) / 63.0)
                .collect(),
        ),
        (
            "goes_y_desc",
            (0..64).map(|i| 0.15 - 0.142 * (i as f64) / 63.0).collect(),
        ),
        ("irregular_asc", vec![-0.12, -0.119, -0.05, 0.0, 0.08, 0.14]),
        (
            "irregular_desc",
            vec![0.14, 0.08, 0.0, -0.05, -0.119, -0.12],
        ),
        ("repeated", vec![-0.1, 0.0, 0.0, 0.1]),
        ("wide_fallback", vec![-1.5, -0.5, 0.5, 1.5]),
    ];
    for (label, axis) in cases {
        let exact = axis_lookup(axis);
        for use_tan in [true, false] {
            let lookup = AxisLookup::new(axis, use_tan);
            let mut cursor = AxisCursor::new();
            let mut probes = vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -2.0, 2.0];
            for &v in axis {
                let r = if use_tan { v.tan() } else { v.sin() };
                probes.extend([r.next_down(), r, r.next_up()]);
            }
            for w in axis.windows(2) {
                let mid = 0.5 * (w[0] + w[1]);
                let r = if use_tan { mid.tan() } else { mid.sin() };
                probes.extend([r - 1e-10, r.next_down(), r, r.next_up(), r + 1e-10]);
            }
            let lo = axis[0].min(*axis.last().unwrap()) - 0.02;
            let hi = axis[0].max(*axis.last().unwrap()) + 0.02;
            for step in 0..400 {
                let a = lo + (hi - lo) * (step as f64) / 399.0;
                if a.abs() < 1.55 {
                    probes.push(if use_tan { a.tan() } else { a.sin() });
                }
            }
            for u in probes {
                let angle = if use_tan { u.atan() } else { u.asin() };
                let want = exact(angle);
                let got = lookup.lookup_ratio(u, &mut cursor);
                assert_eq!(got, want, "{label} use_tan={use_tan} u={u:?}");
            }
        }
    }
}

#[test]
fn grid_samples_luts_match_scalar_coloring_and_dqf() {
    let vis_u16 = GridSamples {
        data: TypedData::I16(vec![0, 500, 1200, 1500, 32767, -1]),
        unsigned_attr: true,
        fill: Some(32767.0),
        scale: 0.001,
        offset: 0.0,
    };
    let v_lut = vis_u16.build_visible_lut(100_000).unwrap();
    for code in [0_i16, 1, 500, 1200, 1500, 32767, -1, -32768] {
        let idx = code as u16 as usize;
        let raw_f = f64::from(code as u16);
        let want = if vis_u16.fill == Some(raw_f) {
            [0, 0]
        } else {
            [colour_visible(raw_f * 0.001)[0], 255]
        };
        assert_eq!(v_lut[idx], want);
    }

    let ir_i16 = GridSamples {
        data: TypedData::I16(vec![0, 400, 1000, -10, 32767]),
        unsigned_attr: false,
        fill: Some(32767.0),
        scale: 0.125,
        offset: 185.0,
    };
    let ir_lut = ir_i16.build_infrared_lut(100_000).unwrap();
    for code in [-100_i16, 0, 40, 400, 1000, 2000, 32767] {
        let idx = code as u16 as usize;
        let raw_f = f64::from(code);
        let want = if ir_i16.fill == Some(raw_f) {
            [0, 0, 0, 0]
        } else {
            let rgb = colour_infrared(raw_f * 0.125 + 185.0);
            [rgb[0], rgb[1], rgb[2], 255]
        };
        assert_eq!(ir_lut[idx], want);
    }

    let dqf_std = GridSamples {
        data: TypedData::U8(vec![0, 1, 2, 255]),
        unsigned_attr: false,
        fill: Some(255.0),
        scale: 1.0,
        offset: 0.0,
    };
    let check = DqfCheck::from_opt(Some(&dqf_std));
    assert!(matches!(check, DqfCheck::U8MaxOne(_)));
    assert!(check.is_ok(0));
    assert!(check.is_ok(1));
    assert!(!check.is_ok(2));
    assert!(!check.is_ok(3));
}

#[test]
fn parse_listing_rejects_case_insensitive_xml_declarations() {
    for bad in [
        "<!doctype foo><ListBucketResult></ListBucketResult>",
        "<!DoCtYpE foo><ListBucketResult></ListBucketResult>",
        "<ListBucketResult><!entity x 'y'></ListBucketResult>",
        "<ListBucketResult><Contents><Key>a.nc</Key></ListBucketResult>",
    ] {
        assert!(parse_listing(bad.as_bytes(), "G19", "infrared").is_err());
    }
}

#[test]
fn read_typed_region_enforces_decoded_limit_before_splitting_and_allows_crops() {
    let calls = AtomicUsize::new(0);
    // Full 8192 x 8192 f32 selection is 256 MiB (> 160 MiB) even though 4 bands
    // would each be 64 MiB (< 160 MiB). Must reject before any slice read.
    let err = read_typed_region_with::<f32, _>(
        Some(&[256, 256]),
        None,
        0,
        8192,
        0,
        8192,
        4,
        MAX_PARALLEL_DECODE_BYTES,
        |_, _, _, _| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(Vec::new())
        },
    );
    assert!(err.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // Same limit applies to DQF byte reads (16384 x 16384 u8 = 256 MiB) and
    // checked arithmetic rejects overflowing dimensions before any allocation.
    let dqf_err = read_typed_region_with::<u8, _>(
        Some(&[256, 256]),
        None,
        0,
        16_384,
        0,
        16_384,
        4,
        MAX_PARALLEL_DECODE_BYTES,
        |_, _, _, _| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(Vec::new())
        },
    );
    assert!(dqf_err.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    let overflow_err = read_typed_region_with::<f32, _>(
        Some(&[256, 256]),
        None,
        0,
        usize::MAX,
        0,
        4,
        4,
        MAX_PARALLEL_DECODE_BYTES,
        |_, _, _, _| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(Vec::new())
        },
    );
    assert!(overflow_err.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // Exact 160 MiB boundary succeeds in checked_region_elems; +1 column fails.
    assert!(checked_region_elems(0, 8192, 0, 5120, 4).is_ok());
    assert!(checked_region_elems(0, 8192, 0, 5121, 4).is_err());

    // A cropped 512 x 512 f32 region from the same 8192 x 8192 chunked grid fits
    // within 160 MiB and assembles exact values.
    let crop = read_typed_region_with::<f32, _>(
        Some(&[256, 256]),
        None,
        1000,
        1512,
        2000,
        2512,
        4,
        MAX_PARALLEL_DECODE_BYTES,
        |r0, r1, c0, c1| {
            calls.fetch_add(1, Ordering::SeqCst);
            let mut out = Vec::with_capacity((r1 - r0) * (c1 - c0));
            for r in r0..r1 {
                for c in c0..c1 {
                    out.push((r * 10_000 + c) as f32);
                }
            }
            Ok(out)
        },
    )
    .unwrap();
    assert!(calls.load(Ordering::SeqCst) > 0);
    assert_eq!(crop.len(), 512 * 512);
    assert_eq!(crop[0], (1000 * 10_000 + 2000) as f32);
    assert_eq!(crop[512 * 512 - 1], (1511 * 10_000 + 2511) as f32);
}

#[test]
fn read_typed_region_bounds_concurrent_decode_buffers_in_band_and_tile_paths() {
    let cell_val =
        |r: usize, c: usize| ((r.wrapping_mul(131) ^ c.wrapping_mul(17)) & 0xffff) as u16;
    let elem_size = std::mem::size_of::<u16>();

    // Band path (num_cr = 9 >= workers = 4) with a tight concurrent decode budget.
    // Assert the deterministic per-call worst-case byte bound independent of thread scheduling.
    let band_budget = 10_240;
    let band_chunk_bytes = 16 * 16 * elem_size;
    let band_plan = plan_region_read(
        Some(&[16, 16]),
        None,
        7,
        135,
        11,
        75,
        elem_size,
        4,
        band_budget,
    )
    .unwrap();
    let (bands_count, max_cr_per_call, band_peak) = match band_plan {
        ReadPlan::Bands {
            bands_count,
            max_cr_per_call,
            peak_bytes,
            ..
        } => (bands_count, max_cr_per_call, peak_bytes),
        other => panic!("expected band plan, got {other:?}"),
    };
    assert_eq!(bands_count, 2);
    assert_eq!(max_cr_per_call, 1);
    assert!(band_peak <= band_budget);
    let band_per_worker_limit = band_budget / bands_count;
    let band_max_call = AtomicUsize::new(0);
    let band_out = execute_read_plan(&band_plan, 7, 135, 11, 75, |r0, r1, c0, c1| {
        assert!(r1 - r0 <= max_cr_per_call * 16);
        let call_bytes =
            (r1 - r0) * (c1 - c0) * elem_size * SLICE_BUFFER_MULTIPLIER + band_chunk_bytes;
        assert!(
            call_bytes <= band_per_worker_limit,
            "band call {call_bytes} bytes exceeded per-worker limit {band_per_worker_limit} \
             (budget {band_budget} / {bands_count} workers)"
        );
        band_max_call.fetch_max(call_bytes, Ordering::SeqCst);
        let mut out = Vec::with_capacity((r1 - r0) * (c1 - c0));
        for r in r0..r1 {
            for c in c0..c1 {
                out.push(cell_val(r, c));
            }
        }
        Ok(out)
    })
    .unwrap();
    assert!(band_max_call.load(Ordering::SeqCst) * bands_count <= band_budget);
    for r in 7..135 {
        for c in 11..75 {
            assert_eq!(band_out[(r - 7) * 64 + (c - 11)], cell_val(r, c));
        }
    }

    // Tile path (num_cr = 2 < workers = 4, num_cc = 8 > 1) with tight decode budget.
    // With 2 workers and 3,584-byte budget (1,792 bytes/worker), an incorrect 2-column
    // group would charge 2 * (16*32*2) + 512 = 2,560 bytes > 1,792 and fail immediately
    // regardless of whether callbacks happen to overlap in time.
    let tile_budget = 3_584;
    let tile_chunk_bytes = 16 * 16 * elem_size;
    let tile_plan = plan_region_read(
        Some(&[16, 16]),
        None,
        5,
        30,
        9,
        125,
        elem_size,
        4,
        tile_budget,
    )
    .unwrap();
    let (tile_workers, cc_per_group, tile_peak) = match tile_plan {
        ReadPlan::Tiles {
            active_workers,
            cc_per_group,
            peak_bytes,
            ..
        } => (active_workers, cc_per_group, peak_bytes),
        other => panic!("expected tile plan, got {other:?}"),
    };
    assert_eq!(tile_workers, 2);
    assert_eq!(cc_per_group, 1);
    assert!(tile_peak <= tile_budget);
    let tile_per_worker_limit = tile_budget / tile_workers;
    let tile_max_call = AtomicUsize::new(0);
    let tile_out = execute_read_plan(&tile_plan, 5, 30, 9, 125, |r0, r1, c0, c1| {
        assert!(r1 - r0 <= 16);
        assert!(c1 - c0 <= cc_per_group * 16);
        let call_bytes =
            (r1 - r0) * (c1 - c0) * elem_size * SLICE_BUFFER_MULTIPLIER + tile_chunk_bytes;
        assert!(
            call_bytes <= tile_per_worker_limit,
            "tile call {call_bytes} bytes exceeded per-worker limit {tile_per_worker_limit} \
             (budget {tile_budget} / {tile_workers} workers)"
        );
        tile_max_call.fetch_max(call_bytes, Ordering::SeqCst);
        let mut out = Vec::with_capacity((r1 - r0) * (c1 - c0));
        for r in r0..r1 {
            for c in c0..c1 {
                out.push(cell_val(r, c));
            }
        }
        Ok(out)
    })
    .unwrap();
    assert!(tile_max_call.load(Ordering::SeqCst) * tile_workers <= tile_budget);
    for r in 5..30 {
        for c in 9..125 {
            assert_eq!(tile_out[(r - 5) * 116 + (c - 9)], cell_val(r, c));
        }
    }

    // Pathological 1x1 chunks on a 1 x 2048 row should group columns rather than
    // issuing 2048 separate slice calls.
    let calls = AtomicUsize::new(0);
    let grouped = read_typed_region_with::<u8, _>(
        Some(&[1, 1]),
        None,
        0,
        1,
        0,
        2048,
        4,
        4096,
        |r0, r1, c0, c1| {
            calls.fetch_add(1, Ordering::SeqCst);
            let mut out = Vec::with_capacity((r1 - r0) * (c1 - c0));
            for c in c0..c1 {
                out.push((c & 0xff) as u8);
            }
            Ok(out)
        },
    )
    .unwrap();
    assert!(calls.load(Ordering::SeqCst) <= 32);
    assert_eq!(grouped.len(), 2048);
    assert_eq!(grouped[1234], (1234 & 0xff) as u8);

    // When even two workers would exceed the decode budget, fall back to one read.
    calls.store(0, Ordering::SeqCst);
    let fallback = read_typed_region_with::<u16, _>(
        Some(&[16, 64]),
        None,
        0,
        32,
        0,
        64,
        4,
        6_000,
        |r0, r1, c0, c1| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(vec![7_u16; (r1 - r0) * (c1 - c0)])
        },
    )
    .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(fallback.len(), 32 * 64);

    // Errors propagate cleanly in both band and tile paths.
    let band_err = read_typed_region_with::<u16, _>(
        Some(&[16, 16]),
        None,
        0,
        64,
        0,
        32,
        4,
        MAX_PARALLEL_DECODE_BYTES,
        |r0, r1, c0, c1| {
            if r0 >= 32 {
                Err("band boom".into())
            } else {
                Ok(vec![0_u16; (r1 - r0) * (c1 - c0)])
            }
        },
    );
    assert_eq!(band_err.unwrap_err(), "band boom");

    let tile_err = read_typed_region_with::<u16, _>(
        Some(&[16, 16]),
        None,
        0,
        32,
        0,
        128,
        4,
        MAX_PARALLEL_DECODE_BYTES,
        |r0, r1, c0, c1| {
            if c0 >= 64 {
                Err("tile boom".into())
            } else {
                Ok(vec![0_u16; (r1 - r0) * (c1 - c0)])
            }
        },
    );
    assert_eq!(tile_err.unwrap_err(), "tile boom");
}

#[test]
fn cropped_render_matches_full_grid_for_modular_longitude_origins() {
    let neg_bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };
    let pos_bounds = Bounds {
        west: 282.0,
        east: 288.0,
        south: 30.0,
        north: 40.0,
    };
    for origin in [-75.0, 285.0, -435.0, 645.0] {
        assert!(sub_satellite_within_bounds(neg_bounds, origin));
        assert!(sub_satellite_within_bounds(pos_bounds, origin));
    }
    for origin in [-137.0, 223.0, -78.0, -72.0, 282.0, 288.0, f64::NAN] {
        assert!(!sub_satellite_within_bounds(neg_bounds, origin));
        assert!(!sub_satellite_within_bounds(pos_bounds, origin));
    }

    let ny = 300;
    let nx = 300;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let full_cmi: Vec<i16> = (0..(ny * nx))
        .map(|i| ((i * 37 + 13) % 1200) as i16)
        .collect();
    let full_dqf: Vec<u8> = (0..(ny * nx))
        .map(|i| if i % 29 == 0 { 2 } else { 0 })
        .collect();

    let semi_major = 6_378_137.0;
    let semi_minor = 6_356_752.314_14;
    let height = 35_786_023.0;

    for sweep_y in [false, true] {
        let geom = ProjectionGeom {
            e2: (semi_major * semi_major - semi_minor * semi_minor) / (semi_major * semi_major),
            ratio_sq: (semi_minor / semi_major).powi(2),
            inv_ratio_sq: (semi_major / semi_minor).powi(2),
            semi_minor,
            r_sat: semi_major + height,
            sweep_y,
        };
        let x_lookup = AxisLookup::new(&x_axis, sweep_y);
        let y_lookup = AxisLookup::new(&y_axis, !sweep_y);

        // Even with width=2 (columns strictly outside the nadir meridian), the
        // sub-satellite probe must run identically for origins 285° and -75°.
        let wide_bounds = Bounds {
            west: -85.0,
            east: -65.0,
            south: 30.0,
            north: 45.0,
        };
        let make_lon = |b: Bounds, width: usize, origin: f64| -> Vec<(f64, f64)> {
            (0..width)
                .map(|col| {
                    let lon = if width > 1 {
                        b.west + (b.east - b.west) * (col as f64) / ((width - 1) as f64)
                    } else {
                        b.west
                    };
                    let lam = (lon - origin).to_radians();
                    (lam.sin(), lam.cos())
                })
                .collect()
        };
        let lon_neg75_w2 = make_lon(wide_bounds, 2, -75.0);
        let lon_285_w2 = make_lon(wide_bounds, 2, 285.0);
        let win_neg75_w2 = needed_source_window(
            wide_bounds,
            -75.0,
            2,
            24,
            ny,
            nx,
            &lon_neg75_w2,
            &x_lookup,
            &y_lookup,
            &geom,
        );
        let win_285_w2 = needed_source_window(
            wide_bounds,
            285.0,
            2,
            24,
            ny,
            nx,
            &lon_285_w2,
            &x_lookup,
            &y_lookup,
            &geom,
        );
        assert_ne!(win_285_w2, (0, ny, 0, nx));
        assert_eq!(win_285_w2, win_neg75_w2);

        for bounds in [
            neg_bounds,
            Bounds {
                west: -78.0,
                east: -72.0,
                south: -5.0,
                north: 5.0,
            },
        ] {
            let width = 64;
            let height_px = 80;
            let total_pixels = width * height_px;
            let mut windows = Vec::new();
            for origin in [-75.0, 285.0] {
                let longitude = make_lon(bounds, width, origin);
                let (y0, y1, x0, x1) = needed_source_window(
                    bounds, origin, width, height_px, ny, nx, &longitude, &x_lookup, &y_lookup,
                    &geom,
                );
                assert_ne!(
                    (y0, y1, x0, x1),
                    (0, ny, 0, nx),
                    "expected crop for origin={origin}"
                );
                windows.push((y0, y1, x0, x1));

                let sub_ny = y1 - y0;
                let sub_nx = x1 - x0;
                let mut crop_cmi = Vec::with_capacity(sub_ny * sub_nx);
                let mut crop_dqf = Vec::with_capacity(sub_ny * sub_nx);
                for r in y0..y1 {
                    crop_cmi.extend_from_slice(&full_cmi[r * nx + x0..r * nx + x1]);
                    crop_dqf.extend_from_slice(&full_dqf[r * nx + x0..r * nx + x1]);
                }

                let full_dqf_samples = GridSamples {
                    data: TypedData::U8(full_dqf.clone()),
                    unsigned_attr: false,
                    fill: Some(255.0),
                    scale: 1.0,
                    offset: 0.0,
                };
                let crop_dqf_samples = GridSamples {
                    data: TypedData::U8(crop_dqf),
                    unsigned_attr: false,
                    fill: Some(255.0),
                    scale: 1.0,
                    offset: 0.0,
                };

                let full_grid = RenderGrid {
                    width,
                    height_px,
                    bounds,
                    longitude: &longitude,
                    x_lookup: &x_lookup,
                    y_lookup: &y_lookup,
                    y_off: 0,
                    x_off: 0,
                    sub_ny: ny,
                    sub_nx: nx,
                    geom: &geom,
                    workers: 2,
                };
                let crop_grid = RenderGrid {
                    y_off: y0,
                    x_off: x0,
                    sub_ny,
                    sub_nx,
                    ..full_grid
                };

                for (visible, scale, offset) in [(true, 0.001, 0.0), (false, 0.1, 195.0)] {
                    let full_data = GridSamples {
                        data: TypedData::I16(full_cmi.clone()),
                        unsigned_attr: visible,
                        fill: Some(32767.0),
                        scale,
                        offset,
                    };
                    let crop_data = GridSamples {
                        data: TypedData::I16(crop_cmi.clone()),
                        unsigned_attr: visible,
                        fill: Some(32767.0),
                        scale,
                        offset,
                    };
                    let full_rendered = render_samples_window(
                        &full_data,
                        Some(&full_dqf_samples),
                        &full_grid,
                        visible,
                        total_pixels,
                    )
                    .expect("full grid render");
                    let crop_rendered = render_samples_window(
                        &crop_data,
                        Some(&crop_dqf_samples),
                        &crop_grid,
                        visible,
                        total_pixels,
                    )
                    .expect("cropped render must contain every projected cell");
                    assert!(full_rendered.2 > 0);
                    assert_eq!(crop_rendered.2, full_rendered.2);
                    assert_eq!(crop_rendered.0, full_rendered.0);
                }
            }
            assert_eq!(windows[0], windows[1]);
        }

        // A projected cell outside the crop window must neither underflow nor be
        // silently dropped: render_rows must report None so the caller can fall back.
        let longitude = make_lon(neg_bounds, 16, 285.0);
        let (y0, y1, x0, x1) = needed_source_window(
            neg_bounds, 285.0, 16, 16, ny, nx, &longitude, &x_lookup, &y_lookup, &geom,
        );
        let too_tight_windows = [
            (y1, y1 + 1, x0, x1), // yi < y_off (would underflow)
            (y0, y0 + 1, x0, x1), // yi >= y_off + sub_ny
            (y0, y1, x1, x1 + 1), // xi < x_off (would underflow)
            (y0, y1, x0, x0 + 1), // xi >= x_off + sub_nx
        ];
        for (ty0, ty1, tx0, tx1) in too_tight_windows {
            let mut out = vec![0_u8; 16 * 16 * 2];
            let tight_grid = RenderGrid {
                width: 16,
                height_px: 16,
                bounds: neg_bounds,
                longitude: &longitude,
                x_lookup: &x_lookup,
                y_lookup: &y_lookup,
                y_off: ty0,
                x_off: tx0,
                sub_ny: ty1 - ty0,
                sub_nx: tx1 - tx0,
                geom: &geom,
                workers: 2,
            };
            assert!(render_rows::<2, _>(&mut out, &tight_grid, |_, _| true).is_none());
        }
    }
}

#[test]
fn axis_lookup_bounds_and_defers_ratio_table_allocation() {
    let normal_axis: Vec<f64> = (0..64).map(|i| -0.14 + 0.28 * (i as f64) / 63.0).collect();
    let mut deferred = AxisLookup::new_without_table(&normal_axis, true);
    assert!(deferred.edges.is_empty());
    let mut cursor = AxisCursor::new();
    for angle in [-0.14_f64, -0.05, 0.0, 0.07, 0.14, -0.2, 0.2] {
        assert_eq!(
            deferred.lookup_ratio(angle.tan(), &mut cursor),
            deferred.exact_angle(angle)
        );
    }
    deferred.prepare_ratio_table();
    assert_eq!(deferred.edges.len(), normal_axis.len() + 1);
    deferred.prepare_ratio_table();
    assert_eq!(deferred.edges.len(), normal_axis.len() + 1);

    // An ordered axis exceeding MAX_EDGE_TABLE_LEN must skip the derived edge
    // table allocation and fall back to exact non-table lookup.
    let oversized_len = AxisLookup::MAX_EDGE_TABLE_LEN + 1;
    let oversized_axis: Vec<f64> = (0..oversized_len)
        .map(|i| -0.15 + 0.30 * (i as f64) / ((oversized_len - 1) as f64))
        .collect();
    let lookup = AxisLookup::new(&oversized_axis, true);
    assert!(lookup.edges.is_empty());
    let mut cursor = AxisCursor::new();
    for angle in [-0.15_f64, -0.1, 0.0, 0.1, 0.15, -0.2, 0.2] {
        assert_eq!(
            lookup.lookup_ratio(angle.tan(), &mut cursor),
            lookup.exact_angle(angle)
        );
    }
}

#[test]
fn planners_budget_separate_raw_and_typed_slice_buffers() {
    // 4096 x 4096 f32 with 64 x 4 chunks and direct-lookup index:
    // Each strip is 64 * 4096 * 4 = 1 MiB. Charging raw + typed (2 MiB/strip)
    // limits 4 workers under 32 MiB to max_cr_per_call = 3 (6 MiB/worker, 24 MiB total)
    // instead of 7 MiB raw + 7 MiB typed = 56 MiB.
    let plan = plan_region_read(
        Some(&[64, 4]),
        None,
        0,
        4096,
        0,
        4096,
        4,
        4,
        MAX_PARALLEL_DECODE_BYTES,
    )
    .unwrap();
    match plan {
        ReadPlan::Bands {
            bands_count,
            max_cr_per_call,
            peak_bytes,
            ..
        } => {
            assert_eq!(bands_count, 4);
            assert_eq!(max_cr_per_call, 3);
            assert!(peak_bytes <= MAX_PARALLEL_DECODE_BYTES);
            let strip_bytes = 64 * 4096 * 4;
            let chunk_bytes = 64 * 4 * 4;
            assert!(
                bands_count * (max_cr_per_call * strip_bytes * 2 + chunk_bytes)
                    <= MAX_PARALLEL_DECODE_BYTES
            );
        }
        other => panic!("expected subdivided bands plan, got {other:?}"),
    }

    // Tile path with 2-buffer accounting: a 2,560-byte budget on 16x16 u16 tiles
    // (chunk = 512 B, 2*tile + chunk = 1,536 B/worker) fits at most 1 worker and
    // must fall back to serial rather than launching two workers that would peak at 3,072 B.
    let tight_tile = plan_region_read(Some(&[16, 16]), None, 5, 30, 9, 125, 2, 4, 2_560).unwrap();
    assert!(matches!(tight_tile, ReadPlan::Serial { .. }));
}

#[test]
fn full_walk_btree_index_limits_subdivisions_without_hurting_goes_or_direct_indexes() {
    // 4096 x 4096 with 64 x 4 chunks = 65,536 chunks. On a v1/v2 B-tree index,
    // each distinct read_slice walks the entire tree; avoid splitting so the index
    // is walked once rather than 12+ times.
    let btree_plan = plan_region_read(
        Some(&[64, 4]),
        Some(65_536),
        0,
        4096,
        0,
        4096,
        4,
        4,
        MAX_PARALLEL_DECODE_BYTES,
    )
    .unwrap();
    assert!(matches!(btree_plan, ReadPlan::Serial { .. }));

    // Direct-lookup index (FixedArray / ExtensibleArray / Implicit) keeps splitting.
    let direct_plan = plan_region_read(
        Some(&[64, 4]),
        None,
        0,
        4096,
        0,
        4096,
        4,
        4,
        MAX_PARALLEL_DECODE_BYTES,
    )
    .unwrap();
    assert!(matches!(direct_plan, ReadPlan::Bands { .. }));

    // Real NOAA GOES CONUS IR (1500 x 2500 i16, 226 x 226 chunks => 84 chunks)
    // and VIS (3000 x 5000 i16, 226 x 226 chunks => 322 chunks) stay well within
    // MAX_FULL_INDEX_WALK_RECORDS and retain full parallel band decoding on v1 B-trees.
    let goes_ir = plan_region_read(
        Some(&[226, 226]),
        Some(84),
        0,
        1500,
        0,
        2500,
        2,
        6,
        MAX_PARALLEL_DECODE_BYTES * 3 / 4,
    )
    .unwrap();
    assert!(matches!(goes_ir, ReadPlan::Bands { bands_count, .. } if bands_count >= 4));

    let goes_vis = plan_region_read(
        Some(&[226, 226]),
        Some(322),
        0,
        3000,
        0,
        5000,
        2,
        6,
        MAX_PARALLEL_DECODE_BYTES * 3 / 4,
    )
    .unwrap();
    assert!(matches!(goes_vis, ReadPlan::Bands { bands_count, .. } if bands_count >= 4));

    // Tile path also bounds total full-index walks: 1 x 2048 with 1x1 chunks
    // (2,048 chunks) caps total_items to MAX_FULL_INDEX_WALK_RECORDS / 2048 = 8.
    let tile_capped =
        plan_region_read(Some(&[1, 1]), Some(2048), 0, 1, 0, 2048, 1, 4, 4096).unwrap();
    match tile_capped {
        ReadPlan::Tiles { total_items, .. } => {
            assert!(total_items * 2048 <= MAX_FULL_INDEX_WALK_RECORDS);
            assert!(total_items >= 2);
        }
        other => panic!("expected capped tile plan, got {other:?}"),
    }

    let tile_serial =
        plan_region_read(Some(&[1, 1]), Some(16_384), 0, 1, 0, 2048, 1, 4, 4096).unwrap();
    assert!(matches!(tile_serial, ReadPlan::Serial { .. }));
}

#[test]
fn contiguous_crop_expansion_preserves_fitting_dqf_mask() {
    // 8192 x 8192 contiguous u8 CMI (64 MiB <= 160 MiB) with f32 DQF (256 MiB > 160 MiB)
    // and a ~38% crop (5000 x 5000 = 25M cells => 100 MiB DQF <= 160 MiB):
    // must NOT expand because the crop fits DQF while the full grid would drop it.
    assert!(!should_expand_contiguous_crop(
        true,
        1,
        Some(4),
        8192,
        8192,
        1000,
        6000,
        1000,
        6000,
    ));

    // Real GOES contiguous visible (3000 x 5000 i16 CMI = 30 MiB, u8 DQF = 15 MiB)
    // with >= 25% crop expands because both full CMI and full DQF fit 160 MiB.
    assert!(should_expand_contiguous_crop(
        true,
        2,
        Some(1),
        3000,
        5000,
        0,
        2000,
        0,
        3000,
    ));

    // When even the cropped DQF exceeds 160 MiB (5000 x 5000 f64 = 200 MiB), expanding
    // cannot discard a usable DQF mask.
    assert!(should_expand_contiguous_crop(
        true,
        1,
        Some(8),
        8192,
        8192,
        1000,
        6000,
        1000,
        6000,
    ));

    // Chunked CMI or crops under 25% never expand.
    assert!(!should_expand_contiguous_crop(
        false,
        2,
        Some(1),
        3000,
        5000,
        0,
        3000,
        0,
        5000,
    ));
    assert!(!should_expand_contiguous_crop(
        true,
        2,
        Some(1),
        3000,
        5000,
        0,
        500,
        0,
        500,
    ));
}

#[test]
fn cmi_dqf_scheduler_enforces_combined_parallel_budget_for_chunked_and_unchunked_dqf() {
    // With 4 I/O workers, a full 4096 x 4096 chunked f32 DQF gets 1 worker / 8 MiB
    // and falls back to a whole-window read (128 MiB >> 8 MiB). Must run sequentially
    // without dropping DQF, and give both sequential reads full worker parallelism.
    let cmi_f32 = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        full_walk_chunks: None,
        elem_size: 4,
    };
    let dqf_f32 = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        full_walk_chunks: None,
        elem_size: 4,
    };
    let sched_4w = plan_cmi_dqf_reads(
        cmi_f32,
        Some(dqf_f32),
        0,
        4096,
        0,
        4096,
        4,
        MAX_PARALLEL_DECODE_BYTES,
    )
    .unwrap();
    match sched_4w {
        PairReadSchedule::Sequential { cmi, dqf } => {
            assert!(matches!(cmi, ReadPlan::Bands { bands_count: 4, .. }));
            assert!(matches!(dqf, ReadPlan::Bands { bands_count: 4, .. }));
            assert!(cmi.peak_bytes() <= MAX_PARALLEL_DECODE_BYTES);
            assert!(dqf.peak_bytes() <= MAX_PARALLEL_DECODE_BYTES);
        }
        other => panic!("expected sequential schedule for 4096x4096 f32 pair, got {other:?}"),
    }

    // Unchunked 4096 x 4096 f32 DQF (64 MiB) must also run sequentially with chunked CMI
    // rather than overlapping against a zero DQF budget.
    let dqf_unchunked_big = RegionPlanSpec {
        chunks: None,
        full_walk_chunks: None,
        elem_size: 4,
    };
    let sched_unchunked = plan_cmi_dqf_reads(
        cmi_f32,
        Some(dqf_unchunked_big),
        0,
        4096,
        0,
        4096,
        4,
        MAX_PARALLEL_DECODE_BYTES,
    )
    .unwrap();
    assert!(matches!(
        sched_unchunked,
        PairReadSchedule::Sequential { .. }
    ));

    // Real NOAA GOES CONUS IR (1500 x 2500 i16 CMI + u8 DQF, 226 x 226 chunks => 84)
    // fits within 32 MiB combined budget for both 4 and 8 I/O workers and stays concurrent.
    let goes_cmi = RegionPlanSpec {
        chunks: Some(&[226, 226]),
        full_walk_chunks: Some(84),
        elem_size: 2,
    };
    let goes_dqf = RegionPlanSpec {
        chunks: Some(&[226, 226]),
        full_walk_chunks: Some(84),
        elem_size: 1,
    };
    for io_workers in [4, 8] {
        let sched = plan_cmi_dqf_reads(
            goes_cmi,
            Some(goes_dqf),
            0,
            1500,
            0,
            2500,
            io_workers,
            MAX_PARALLEL_DECODE_BYTES,
        )
        .unwrap();
        match sched {
            PairReadSchedule::Concurrent { cmi, dqf } => {
                assert!(cmi.peak_bytes() + dqf.peak_bytes() <= MAX_PARALLEL_DECODE_BYTES);
            }
            other => {
                panic!("expected concurrent GOES IR schedule for {io_workers}w, got {other:?}")
            }
        }
    }

    // Small unchunked DQF (1500 x 2500 u8) + chunked GOES IR CMI also stays concurrent
    // within the 32 MiB combined budget.
    let goes_dqf_contig = RegionPlanSpec {
        chunks: None,
        full_walk_chunks: None,
        elem_size: 1,
    };
    let sched_mixed = plan_cmi_dqf_reads(
        goes_cmi,
        Some(goes_dqf_contig),
        0,
        1500,
        0,
        2500,
        4,
        MAX_PARALLEL_DECODE_BYTES,
    )
    .unwrap();
    match sched_mixed {
        PairReadSchedule::Concurrent { cmi, dqf } => {
            assert!(cmi.peak_bytes() + dqf.peak_bytes() <= MAX_PARALLEL_DECODE_BYTES);
        }
        other => panic!("expected concurrent mixed GOES schedule, got {other:?}"),
    }

    // Oversized DQF (> 160 MiB) is skipped cleanly without starving CMI.
    let cmi_u8_8k = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        full_walk_chunks: None,
        elem_size: 1,
    };
    let dqf_f32_8k = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        full_walk_chunks: None,
        elem_size: 4,
    };
    let sched_cmi_only = plan_cmi_dqf_reads(
        cmi_u8_8k,
        Some(dqf_f32_8k),
        0,
        8192,
        0,
        8192,
        4,
        MAX_PARALLEL_DECODE_BYTES,
    )
    .unwrap();
    assert!(matches!(sched_cmi_only, PairReadSchedule::CmiOnly(_)));
}

#[test]
fn fallible_thread_spawning_falls_back_to_serial_in_band_tile_dqf_and_render_paths() {
    let cell_val =
        |r: usize, c: usize| ((r.wrapping_mul(137) ^ c.wrapping_mul(29)) & 0xffff) as u16;
    let slice_reader = |r0: usize, r1: usize, c0: usize, c1: usize| {
        let mut out = Vec::with_capacity((r1 - r0) * (c1 - c0));
        for r in r0..r1 {
            for c in c0..c1 {
                out.push(cell_val(r, c));
            }
        }
        Ok(out)
    };

    // Band path with 4 planned bands: test both immediate failure (limit=0) and
    // partial failure after one worker already started (limit=1).
    let band_plan = plan_region_read(
        Some(&[16, 16]),
        None,
        3,
        67,
        5,
        37,
        2,
        4,
        MAX_PARALLEL_DECODE_BYTES,
    )
    .unwrap();
    assert!(matches!(band_plan, ReadPlan::Bands { bands_count, .. } if bands_count >= 3));
    let expected_band = slice_reader(3, 67, 5, 37).unwrap();
    for limit in [0, 1] {
        let saw_full_serial = AtomicBool::new(false);
        let got = with_test_spawn_limit(limit, || {
            execute_read_plan(&band_plan, 3, 67, 5, 37, |r0, r1, c0, c1| {
                if (r0, r1, c0, c1) == (3, 67, 5, 37) {
                    saw_full_serial.store(true, Ordering::SeqCst);
                }
                slice_reader(r0, r1, c0, c1)
            })
        })
        .unwrap();
        assert!(
            saw_full_serial.load(Ordering::SeqCst),
            "band limit={limit} should fall back to serial full-region read"
        );
        assert_eq!(got, expected_band);
    }

    // Tile path with 4 workers: test both limit=0 and partial failure limit=1.
    let tile_plan = plan_region_read(
        Some(&[16, 16]),
        None,
        5,
        30,
        9,
        125,
        2,
        4,
        MAX_PARALLEL_DECODE_BYTES,
    )
    .unwrap();
    assert!(matches!(tile_plan, ReadPlan::Tiles { active_workers, .. } if active_workers >= 3));
    let expected_tile = slice_reader(5, 30, 9, 125).unwrap();
    for limit in [0, 1] {
        let saw_full_serial = AtomicBool::new(false);
        let got = with_test_spawn_limit(limit, || {
            execute_read_plan(&tile_plan, 5, 30, 9, 125, |r0, r1, c0, c1| {
                if (r0, r1, c0, c1) == (5, 30, 9, 125) {
                    saw_full_serial.store(true, Ordering::SeqCst);
                }
                slice_reader(r0, r1, c0, c1)
            })
        })
        .unwrap();
        assert!(
            saw_full_serial.load(Ordering::SeqCst),
            "tile limit={limit} should fall back to serial full-region read"
        );
        assert_eq!(got, expected_tile);
    }

    // Nested exhaustion: Concurrent CMI + DQF schedule with limit=0 (DQF cannot start)
    // and limit=1 (DQF starts on the single remaining slot, then nested CMI band workers
    // cannot start and fall back serially without unwinding).
    let schedule = PairReadSchedule::Concurrent {
        cmi: band_plan.clone(),
        dqf: ReadPlan::Serial {
            total_elems: 64 * 32,
            peak_bytes: 64 * 32 * 2,
        },
    };
    for limit in [0, 1] {
        let (cmi_res, dqf_opt) = with_test_spawn_limit(limit, || {
            execute_cmi_dqf_schedule(
                &schedule,
                |plan| execute_read_plan(plan, 3, 67, 5, 37, slice_reader),
                |plan| {
                    execute_read_plan(plan, 3, 67, 5, 37, |r0, r1, c0, c1| {
                        Ok(vec![0_u8; (r1 - r0) * (c1 - c0)])
                    })
                },
            )
        });
        assert_eq!(cmi_res.unwrap(), expected_band);
        assert_eq!(dqf_opt.unwrap().len(), 64 * 32);
    }

    // render_rows also degrades cleanly without panicking when worker threads cannot start.
    let ny = 64;
    let nx = 64;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };
    let semi_major = 6_378_137.0;
    let semi_minor = 6_356_752.314_14;
    let geom = ProjectionGeom {
        e2: (semi_major * semi_major - semi_minor * semi_minor) / (semi_major * semi_major),
        ratio_sq: (semi_minor / semi_major).powi(2),
        inv_ratio_sq: (semi_major / semi_minor).powi(2),
        semi_minor,
        r_sat: semi_major + 35_786_023.0,
        sweep_y: false,
    };
    let x_lookup = AxisLookup::new(&x_axis, false);
    let y_lookup = AxisLookup::new(&y_axis, true);
    let longitude: Vec<_> = (0..32)
        .map(|col| {
            let lon = bounds.west + (bounds.east - bounds.west) * (col as f64) / 31.0;
            let lam = (lon - (-75.0)).to_radians();
            (lam.sin(), lam.cos())
        })
        .collect();
    let grid = RenderGrid {
        width: 32,
        height_px: 32,
        bounds,
        longitude: &longitude,
        x_lookup: &x_lookup,
        y_lookup: &y_lookup,
        y_off: 0,
        x_off: 0,
        sub_ny: ny,
        sub_nx: nx,
        geom: &geom,
        workers: 4,
    };
    let mut ref_out = vec![0_u8; 32 * 32 * 2];
    let ref_valid = render_rows::<2, _>(&mut ref_out, &grid, |cell, dst| {
        dst[0] = (cell & 0xff) as u8;
        dst[1] = 255;
        true
    })
    .unwrap();
    for limit in [0, 1] {
        let mut out = vec![0_u8; 32 * 32 * 2];
        let valid = with_test_spawn_limit(limit, || {
            render_rows::<2, _>(&mut out, &grid, |cell, dst| {
                dst[0] = (cell & 0xff) as u8;
                dst[1] = 255;
                true
            })
        })
        .unwrap();
        assert_eq!(valid, ref_valid);
        assert_eq!(out, ref_out);
    }
}
