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
        ReadBudget::default_goes(),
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
        ReadBudget::default_goes(),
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
        ReadBudget::default_goes(),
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
        ReadBudget::default_goes(),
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

    // Band path (num_cr = 9 >= workers = 4) with a tight concurrent decode budget that
    // includes the live destination (128 * 64 * 2 = 16,384 B) plus 10,240 B scratch.
    // Assert the deterministic per-call worst-case byte bound independent of thread scheduling.
    let band_dest = (135 - 7) * (75 - 11) * elem_size;
    let band_scratch = 10_240;
    let band_budget = band_dest + band_scratch;
    let band_chunk_bytes = 16 * 16 * elem_size;
    let band_plan = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[16, 16]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size,
            is_full_dataset: false,
        },
        7,
        135,
        11,
        75,
        4,
        ReadBudget::with_parallel_total(band_budget),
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
    assert!(band_peak >= band_dest);
    assert!(band_peak <= band_budget);
    let band_per_worker_limit = band_scratch / bands_count;
    let band_max_call = AtomicUsize::new(0);
    let band_out = execute_read_plan(&band_plan, 7, 135, 11, 75, |r0, r1, c0, c1| {
        assert!(r1 - r0 <= max_cr_per_call * 16);
        let call_bytes =
            (r1 - r0) * (c1 - c0) * elem_size * SLICE_BUFFER_MULTIPLIER + band_chunk_bytes;
        assert!(
            call_bytes <= band_per_worker_limit,
            "band call {call_bytes} bytes exceeded per-worker limit {band_per_worker_limit} \
             (scratch {band_scratch} / {bands_count} workers)"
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
    assert!(band_dest + band_max_call.load(Ordering::SeqCst) * bands_count <= band_budget);
    for r in 7..135 {
        for c in 11..75 {
            assert_eq!(band_out[(r - 7) * 64 + (c - 11)], cell_val(r, c));
        }
    }

    // Tile path (num_cr = 2 < workers = 4, num_cc = 8 > 1) with tight decode budget
    // including the live destination (25 * 116 * 2 = 5,800 B) plus 3,584 B scratch.
    // With 2 workers and 3,584-byte scratch (1,792 bytes/worker), an incorrect 2-column
    // group would charge 2 * (16*32*2) + 512 = 2,560 bytes > 1,792 and fail immediately
    // regardless of whether callbacks happen to overlap in time.
    let tile_dest = (30 - 5) * (125 - 9) * elem_size;
    let tile_scratch = 3_584;
    let tile_budget = tile_dest + tile_scratch;
    let tile_chunk_bytes = 16 * 16 * elem_size;
    let tile_plan = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[16, 16]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size,
            is_full_dataset: false,
        },
        5,
        30,
        9,
        125,
        4,
        ReadBudget::with_parallel_total(tile_budget),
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
    assert!(tile_peak >= tile_dest);
    assert!(tile_peak <= tile_budget);
    let tile_per_worker_limit = tile_scratch / tile_workers;
    let tile_max_call = AtomicUsize::new(0);
    let tile_out = execute_read_plan(&tile_plan, 5, 30, 9, 125, |r0, r1, c0, c1| {
        assert!(r1 - r0 <= 16);
        assert!(c1 - c0 <= cc_per_group * 16);
        let call_bytes =
            (r1 - r0) * (c1 - c0) * elem_size * SLICE_BUFFER_MULTIPLIER + tile_chunk_bytes;
        assert!(
            call_bytes <= tile_per_worker_limit,
            "tile call {call_bytes} bytes exceeded per-worker limit {tile_per_worker_limit} \
             (scratch {tile_scratch} / {tile_workers} workers)"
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
    assert!(tile_dest + tile_max_call.load(Ordering::SeqCst) * tile_workers <= tile_budget);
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
        ReadBudget::with_parallel_total(2048 + 4096),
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
        ReadBudget::with_parallel_total(32 * 64 * 2 + 6_000),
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
        ReadBudget::default_goes(),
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
        ReadBudget::default_goes(),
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
                        None,
                        &full_grid,
                        visible,
                        total_pixels,
                    )
                    .expect("full grid render");
                    let crop_rendered = render_samples_window(
                        &crop_data,
                        Some(&crop_dqf_samples),
                        None,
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
    // 4096 x 4096 f32 (64 MiB destination) with 64 x 4 chunks and direct-lookup index:
    // Under the default budget (128 MiB live total, 32 MiB transient scratch), each strip
    // is 64 * 4096 * 4 = 1 MiB. Charging raw + typed (2 MiB/strip) limits 4 workers to
    // max_cr_per_call = 3 (6 MiB/worker, 24 MiB scratch, 88 MiB total including live
    // destination) instead of 7 MiB raw + 7 MiB typed = 56 MiB scratch.
    let dest_bytes = 4096 * 4096 * 4;
    let plan = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[64, 4]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 4,
            is_full_dataset: true,
        },
        0,
        4096,
        0,
        4096,
        4,
        ReadBudget::default_goes(),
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
            assert!(peak_bytes >= dest_bytes);
            assert!(peak_bytes <= MAX_PARALLEL_DECODE_BYTES);
            assert!(peak_bytes - dest_bytes <= MAX_PARALLEL_SCRATCH_BYTES);
            let strip_bytes = 64 * 4096 * 4;
            let chunk_bytes = 64 * 4 * 4;
            assert!(
                bands_count * (max_cr_per_call * strip_bytes * 2 + chunk_bytes)
                    <= MAX_PARALLEL_SCRATCH_BYTES
            );
        }
        other => panic!("expected subdivided bands plan, got {other:?}"),
    }

    // Tile path with 2-buffer accounting: destination (5,800 B) + 2,560-byte scratch on
    // 16x16 u16 tiles (chunk = 512 B, 2*tile + chunk = 1,536 B/worker) fits at most 1 worker
    // and must fall back to serial rather than launching two workers (3,072 B scratch).
    let tight_tile = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[16, 16]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 2,
            is_full_dataset: false,
        },
        5,
        30,
        9,
        125,
        4,
        ReadBudget::with_parallel_total((30 - 5) * (125 - 9) * 2 + 2_560),
    )
    .unwrap();
    assert!(matches!(tight_tile, ReadPlan::Serial { .. }));
}

#[test]
fn full_walk_btree_index_limits_subdivisions_without_hurting_goes_or_direct_indexes() {
    // 4096 x 4096 with 64 x 4 chunks = 65,536 chunks. On a v1/v2 B-tree index,
    // each distinct read_slice walks the entire tree; avoid splitting so the index
    // is walked once rather than 12+ times.
    let btree_plan = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[64, 4]),
            full_walk_chunks: Some(65_536),
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 4,
            is_full_dataset: true,
        },
        0,
        4096,
        0,
        4096,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(btree_plan, ReadPlan::Serial { .. }));

    // Direct-lookup index (FixedArray / ExtensibleArray / Implicit) keeps splitting.
    let direct_plan = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[64, 4]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 4,
            is_full_dataset: true,
        },
        0,
        4096,
        0,
        4096,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(direct_plan, ReadPlan::Bands { .. }));

    // Real NOAA GOES CONUS IR (1500 x 2500 i16, 226 x 226 chunks => 84 chunks),
    // CONUS VIS (3000 x 5000 i16, 226 x 226 chunks => 322 chunks), and Full Disk IR
    // (5424 x 5424 i16, 226 x 226 chunks => 576 chunks) stay well within
    // MAX_FULL_INDEX_WALK_RECORDS and retain parallel band decoding on v1 B-trees
    // even with standard GOES Shuffle+Deflate 2x chunk filter scratch.
    let goes_cmi_scratch = ChunkFilterScratch::BoundedBytes(226 * 226 * 2 * 2);
    let goes_ir = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[226, 226]),
            full_walk_chunks: Some(84),
            chunk_filter_scratch: goes_cmi_scratch,
            elem_size: 2,
            is_full_dataset: true,
        },
        0,
        1500,
        0,
        2500,
        6,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(goes_ir, ReadPlan::Bands { bands_count, .. } if bands_count >= 4));

    let goes_vis = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[226, 226]),
            full_walk_chunks: Some(322),
            chunk_filter_scratch: goes_cmi_scratch,
            elem_size: 2,
            is_full_dataset: true,
        },
        0,
        3000,
        0,
        5000,
        6,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(goes_vis, ReadPlan::Bands { bands_count, .. } if bands_count >= 4));

    let goes_fd_ir = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[226, 226]),
            full_walk_chunks: Some(576),
            chunk_filter_scratch: goes_cmi_scratch,
            elem_size: 2,
            is_full_dataset: true,
        },
        0,
        5424,
        0,
        5424,
        6,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(goes_fd_ir, ReadPlan::Bands { bands_count, .. } if bands_count >= 4));

    // Tile path also bounds total full-index walks: 1 x 2048 with 1x1 chunks
    // (2,048 chunks) caps total_items to MAX_FULL_INDEX_WALK_RECORDS / 2048 = 8.
    let tile_capped = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[1, 1]),
            full_walk_chunks: Some(2048),
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 1,
            is_full_dataset: true,
        },
        0,
        1,
        0,
        2048,
        4,
        ReadBudget::with_parallel_total(2048 + 4096),
    )
    .unwrap();
    match tile_capped {
        ReadPlan::Tiles { total_items, .. } => {
            assert!(total_items * 2048 <= MAX_FULL_INDEX_WALK_RECORDS);
            assert!(total_items >= 2);
        }
        other => panic!("expected capped tile plan, got {other:?}"),
    }

    let tile_serial = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[1, 1]),
            full_walk_chunks: Some(16_384),
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 1,
            is_full_dataset: true,
        },
        0,
        1,
        0,
        2048,
        4,
        ReadBudget::with_parallel_total(2048 + 4096),
    )
    .unwrap();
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
    // 4096 x 4096 f32 CMI (64 MiB) + f32 DQF (64 MiB) = 128 MiB live destinations alone.
    // Must run sequentially without dropping DQF; CMI gets parallel bands within 128 MiB,
    // and sequential DQF reserves CMI's 64 MiB destination so it stays memory-bounded.
    let cmi_f32 = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 4,
        is_full_dataset: true,
    };
    let dqf_f32 = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 4,
        is_full_dataset: true,
    };
    let sched_4w = plan_cmi_dqf_reads(
        cmi_f32,
        Some(dqf_f32),
        0,
        4096,
        0,
        4096,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    let f32_dest = 4096 * 4096 * 4;
    match sched_4w {
        PairReadSchedule::Sequential { cmi, dqf, .. } => {
            assert!(matches!(cmi, ReadPlan::Bands { bands_count: 4, .. }));
            assert!(cmi.peak_bytes() >= f32_dest);
            assert!(cmi.peak_bytes() <= MAX_PARALLEL_DECODE_BYTES);
            // Holding CMI (64 MiB) leaves 0 parallel scratch under 128 MiB and 96 MiB for
            // serial slices under 160 MiB, so full-dataset DQF uses single-buffer RawFull.
            assert!(matches!(dqf, ReadPlan::RawFull { .. }));
            assert!(f32_dest + dqf.peak_bytes() <= MAX_READ_BYTES);
        }
        other => panic!("expected sequential schedule for 4096x4096 f32 pair, got {other:?}"),
    }

    // Unchunked 4096 x 4096 f32 DQF (64 MiB) must also run sequentially with chunked CMI
    // rather than overlapping past the live destination budget.
    let dqf_unchunked_big = RegionPlanSpec {
        chunks: None,
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 4,
        is_full_dataset: true,
    };
    let sched_unchunked = plan_cmi_dqf_reads(
        cmi_f32,
        Some(dqf_unchunked_big),
        0,
        4096,
        0,
        4096,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(
        sched_unchunked,
        PairReadSchedule::Sequential {
            cmi: ReadPlan::Bands { .. },
            dqf: ReadPlan::RawFull { .. },
            ..
        }
    ));

    // Real NOAA GOES CONUS IR (1500 x 2500 i16 + u8, 226 x 226 chunks => 84),
    // GOES CONUS VIS (3000 x 5000 i16 + u8, 226 x 226 => 322), and GOES Full Disk IR
    // (5424 x 5424 i16 + u8, 226 x 226 => 576) stay concurrent with live destinations
    // included in peak_bytes and transient scratch capped at MAX_PARALLEL_SCRATCH_BYTES,
    // including 2x Shuffle+Deflate chunk scratch.
    for (label, ny, nx, walk_chunks) in [
        ("goes_conus_ir", 1500, 2500, 84),
        ("goes_conus_vis", 3000, 5000, 322),
        ("goes_fulldisk_ir", 5424, 5424, 576),
    ] {
        let cmi_spec = RegionPlanSpec {
            chunks: Some(&[226, 226]),
            full_walk_chunks: Some(walk_chunks),
            chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(226 * 226 * 2 * 2),
            elem_size: 2,
            is_full_dataset: true,
        };
        let dqf_spec = RegionPlanSpec {
            chunks: Some(&[226, 226]),
            full_walk_chunks: Some(walk_chunks),
            chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(226 * 226 * 2),
            elem_size: 1,
            is_full_dataset: true,
        };
        let cmi_dest = ny * nx * 2;
        let dqf_dest = ny * nx;
        for io_workers in [4, 8] {
            let sched = plan_cmi_dqf_reads(
                cmi_spec,
                Some(dqf_spec),
                0,
                ny,
                0,
                nx,
                io_workers,
                ReadBudget::default_goes(),
            )
            .unwrap();
            match sched {
                PairReadSchedule::Concurrent { cmi, dqf } => {
                    assert!(cmi.peak_bytes() >= cmi_dest, "{label} {io_workers}w");
                    assert!(dqf.peak_bytes() >= dqf_dest, "{label} {io_workers}w");
                    assert!(
                        cmi.peak_bytes() + dqf.peak_bytes() <= MAX_PARALLEL_DECODE_BYTES,
                        "{label} {io_workers}w combined peak exceeded"
                    );
                    assert!(
                        (cmi.peak_bytes() - cmi_dest) + (dqf.peak_bytes() - dqf_dest)
                            <= MAX_PARALLEL_SCRATCH_BYTES,
                        "{label} {io_workers}w combined scratch exceeded"
                    );
                }
                other => {
                    panic!("expected concurrent {label} schedule for {io_workers}w, got {other:?}")
                }
            }
        }
    }

    // Small unchunked DQF (1500 x 2500 u8) + chunked GOES IR CMI also stays concurrent
    // even under a tight 32 MiB combined budget (including live destinations).
    let goes_cmi = RegionPlanSpec {
        chunks: Some(&[226, 226]),
        full_walk_chunks: Some(84),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 2,
        is_full_dataset: true,
    };
    let goes_dqf_contig = RegionPlanSpec {
        chunks: None,
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: true,
    };
    let tight_32m = ReadBudget::with_parallel_total(32 * 1024 * 1024);
    let sched_mixed = plan_cmi_dqf_reads(
        goes_cmi,
        Some(goes_dqf_contig),
        0,
        1500,
        0,
        2500,
        4,
        tight_32m,
    )
    .unwrap();
    match sched_mixed {
        PairReadSchedule::Concurrent { cmi, dqf } => {
            assert!(cmi.peak_bytes() + dqf.peak_bytes() <= 32 * 1024 * 1024);
        }
        other => panic!("expected concurrent mixed GOES schedule, got {other:?}"),
    }

    // Oversized DQF (> 160 MiB) is skipped cleanly without starving CMI.
    let cmi_u8_8k = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: true,
    };
    let dqf_f32_8k = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 4,
        is_full_dataset: true,
    };
    let sched_cmi_only = plan_cmi_dqf_reads(
        cmi_u8_8k,
        Some(dqf_f32_8k),
        0,
        8192,
        0,
        8192,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(sched_cmi_only, PairReadSchedule::CmiOnly(_)));
}

#[test]
fn fallible_thread_spawning_drains_budgeted_work_in_band_tile_dqf_and_render_paths() {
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

    // Band path with 4 planned bands: test immediate failure (limit=0) and partial
    // failure (limit=1). Must drain budgeted sub-bands without whole-window fallback.
    let band_plan = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[16, 16]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 2,
            is_full_dataset: false,
        },
        3,
        67,
        5,
        37,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    let max_cr_per_call = match band_plan {
        ReadPlan::Bands {
            bands_count,
            max_cr_per_call,
            ..
        } if bands_count >= 3 => max_cr_per_call,
        other => panic!("expected multi-band plan, got {other:?}"),
    };
    let expected_band = slice_reader(3, 67, 5, 37).unwrap();
    for limit in [0, 1] {
        let saw_whole_window = AtomicBool::new(false);
        let calls = AtomicUsize::new(0);
        let got = with_test_spawn_limit(limit, || {
            execute_read_plan(&band_plan, 3, 67, 5, 37, |r0, r1, c0, c1| {
                calls.fetch_add(1, Ordering::SeqCst);
                if (r0, r1, c0, c1) == (3, 67, 5, 37) {
                    saw_whole_window.store(true, Ordering::SeqCst);
                }
                assert!(r1 - r0 <= max_cr_per_call * 16);
                slice_reader(r0, r1, c0, c1)
            })
        })
        .unwrap();
        assert!(
            !saw_whole_window.load(Ordering::SeqCst),
            "band limit={limit} must drain budgeted bands without whole-window read"
        );
        assert!(calls.load(Ordering::SeqCst) >= 3);
        assert_eq!(got, expected_band);
    }

    // Tile path with 4 workers: test limit=0 and partial failure limit=1.
    // Must drain budgeted tiles without whole-window fallback.
    let tile_plan = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[16, 16]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 2,
            is_full_dataset: false,
        },
        5,
        30,
        9,
        125,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    let cc_per_group = match tile_plan {
        ReadPlan::Tiles {
            active_workers,
            cc_per_group,
            ..
        } if active_workers >= 3 => cc_per_group,
        other => panic!("expected multi-worker tile plan, got {other:?}"),
    };
    let expected_tile = slice_reader(5, 30, 9, 125).unwrap();
    for limit in [0, 1] {
        let saw_whole_window = AtomicBool::new(false);
        let calls = AtomicUsize::new(0);
        let got = with_test_spawn_limit(limit, || {
            execute_read_plan(&tile_plan, 5, 30, 9, 125, |r0, r1, c0, c1| {
                calls.fetch_add(1, Ordering::SeqCst);
                if (r0, r1, c0, c1) == (5, 30, 9, 125) {
                    saw_whole_window.store(true, Ordering::SeqCst);
                }
                assert!(r1 - r0 <= 16);
                assert!(c1 - c0 <= cc_per_group * 16);
                slice_reader(r0, r1, c0, c1)
            })
        })
        .unwrap();
        assert!(
            !saw_whole_window.load(Ordering::SeqCst),
            "tile limit={limit} must drain budgeted tiles without whole-window read"
        );
        assert!(calls.load(Ordering::SeqCst) >= 2);
        assert_eq!(got, expected_tile);
    }

    // Nested exhaustion: Concurrent CMI + DQF schedule with limit=0 (DQF cannot start)
    // and limit=1 (DQF starts on the single remaining slot, then nested CMI band workers
    // cannot start). Neither limit may issue an oversized whole-window CMI read.
    let schedule = PairReadSchedule::Concurrent {
        cmi: band_plan.clone(),
        dqf: ReadPlan::Serial {
            total_elems: 64 * 32,
            peak_bytes: 64 * 32 * 2,
        },
    };
    for limit in [0, 1] {
        let saw_whole_window = AtomicBool::new(false);
        let (cmi_res, dqf_opt) = with_test_spawn_limit(limit, || {
            execute_cmi_dqf_schedule(
                &schedule,
                |plan| {
                    execute_read_plan(plan, 3, 67, 5, 37, |r0, r1, c0, c1| {
                        if (r0, r1, c0, c1) == (3, 67, 5, 37) {
                            saw_whole_window.store(true, Ordering::SeqCst);
                        }
                        assert!(r1 - r0 <= max_cr_per_call * 16);
                        slice_reader(r0, r1, c0, c1)
                    })
                },
                |plan, _window| {
                    execute_read_plan(plan, 3, 67, 5, 37, |r0, r1, c0, c1| {
                        Ok(vec![0_u8; (r1 - r0) * (c1 - c0)])
                    })
                },
            )
        });
        assert!(!saw_whole_window.load(Ordering::SeqCst));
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

#[test]
fn render_rows_releases_queue_lock_before_rendering_chunks() {
    use std::collections::HashSet;
    use std::sync::{Condvar, Mutex};
    use std::thread::ThreadId;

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
    let longitude: Vec<_> = (0..16)
        .map(|col| {
            let lon = bounds.west + (bounds.east - bounds.west) * (col as f64) / 15.0;
            let lam = (lon - (-75.0)).to_radians();
            (lam.sin(), lam.cos())
        })
        .collect();
    let grid = RenderGrid {
        width: 16,
        height_px: 16,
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

    // Each worker registers its ThreadId while inside the callback and removes it before
    // exiting. All sampled pixels share one test-wide deadline; if the deadline expires,
    // remaining pixels finish immediately without waiting and the timeout is terminal so
    // serialized execution can never pass.
    struct Rendezvous {
        active: HashSet<ThreadId>,
        concurrent: bool,
        timed_out: bool,
    }
    let run_rendezvous = |timeout: Duration| -> (usize, bool, bool) {
        let state = (
            Mutex::new(Rendezvous {
                active: HashSet::new(),
                concurrent: false,
                timed_out: false,
            }),
            Condvar::new(),
        );
        let done = AtomicBool::new(false);
        let deadline = std::time::Instant::now() + timeout;
        let mut out = vec![0_u8; 16 * 16 * 2];
        let valid = render_rows::<2, _>(&mut out, &grid, |cell, dst| {
            if !done.load(Ordering::Acquire) {
                let (lock, cvar) = &state;
                let tid = std::thread::current().id();
                let mut guard = lock.lock().unwrap();
                if !guard.concurrent && !guard.timed_out {
                    guard.active.insert(tid);
                    if guard.active.len() >= 2 {
                        guard.concurrent = true;
                        done.store(true, Ordering::Release);
                        cvar.notify_all();
                    } else {
                        while !guard.concurrent && !guard.timed_out {
                            let Some(remaining) = deadline
                                .checked_duration_since(std::time::Instant::now())
                                .filter(|d| !d.is_zero())
                            else {
                                guard.timed_out = true;
                                done.store(true, Ordering::Release);
                                cvar.notify_all();
                                break;
                            };
                            let (next_guard, wait_res) =
                                cvar.wait_timeout(guard, remaining).unwrap();
                            guard = next_guard;
                            if guard.concurrent {
                                break;
                            }
                            if wait_res.timed_out() {
                                guard.timed_out = true;
                                done.store(true, Ordering::Release);
                                cvar.notify_all();
                                break;
                            }
                        }
                    }
                    guard.active.remove(&tid);
                }
            }
            dst[0] = (cell & 0xff) as u8;
            dst[1] = 255;
            true
        })
        .unwrap();
        let final_state = state.0.lock().unwrap();
        assert!(final_state.active.is_empty());
        (valid, final_state.concurrent, final_state.timed_out)
    };

    let (valid, concurrent, timed_out) = run_rendezvous(Duration::from_secs(2));
    assert!(valid > 0);
    assert!(
        concurrent && !timed_out,
        "render_rows could not establish concurrent chunk overlap before deadline \
         (concurrent={concurrent}, timed_out={timed_out})"
    );

    // When extra workers cannot start, the single test-wide deadline must expire once
    // and let all remaining pixels complete immediately without reporting overlap.
    let started = std::time::Instant::now();
    let (serial_valid, serial_concurrent, serial_timed_out) =
        with_test_spawn_limit(0, || run_rendezvous(Duration::from_millis(50)));
    assert!(serial_valid > 0);
    assert!(!serial_concurrent);
    assert!(serial_timed_out);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "single test-wide deadline must not wait once per sampled pixel"
    );
}

#[test]
fn parallel_decode_budget_accounts_for_live_destinations_and_sequential_cmi_retention() {
    // 4096 x 4096 i16 CMI (32 MiB dest) + u8 DQF (16 MiB dest) = 48 MiB live destinations.
    // Under a 32 MiB concurrent budget, this must NOT pass the concurrent check and neither
    // dataset may launch parallel workers that ignore its live destination.
    let cmi_i16 = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 2,
        is_full_dataset: true,
    };
    let dqf_u8 = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: true,
    };
    let budget_32m = ReadBudget::with_parallel_total(32 * 1024 * 1024);
    let sched = plan_cmi_dqf_reads(cmi_i16, Some(dqf_u8), 0, 4096, 0, 4096, 4, budget_32m).unwrap();
    match sched {
        PairReadSchedule::Sequential { cmi, dqf, .. } => {
            assert!(matches!(cmi, ReadPlan::Serial { .. }));
            assert!(matches!(dqf, ReadPlan::Serial { .. }));
        }
        other => panic!("48 MiB live destinations must not fit 32 MiB budget, got {other:?}"),
    }

    // Sequential DQF planning must reserve the completed CMI destination:
    // 1024 x 1024 contiguous f32 CMI (4 MiB dest) + chunked u8 DQF (1 MiB dest).
    // With a 5.5 MiB parallel total budget, CMI retains 4 MiB, leaving 1.5 MiB total
    // (1 MiB dest + 0.5 MiB scratch) for parallel DQF.
    let cmi_contig_4m = RegionPlanSpec {
        chunks: None,
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 4,
        is_full_dataset: false,
    };
    let dqf_chunked_1m = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: false,
    };
    let cmi_dest = 1024 * 1024 * 4;
    let dqf_dest = 1024 * 1024;
    let tight_seq_budget = ReadBudget {
        parallel_total_bytes: cmi_dest + dqf_dest + 512 * 1024,
        parallel_scratch_bytes: 1024 * 1024,
        serial_slice_peak_bytes: MAX_READ_BYTES,
        max_peak_bytes: MAX_SINGLE_READ_PEAK_BYTES,
    };
    let sched_seq = plan_cmi_dqf_reads(
        cmi_contig_4m,
        Some(dqf_chunked_1m),
        0,
        1024,
        0,
        1024,
        4,
        tight_seq_budget,
    )
    .unwrap();
    match sched_seq {
        PairReadSchedule::Sequential { dqf, .. } => {
            assert!(matches!(dqf, ReadPlan::Bands { bands_count, .. } if bands_count >= 2));
            assert!(dqf.peak_bytes() >= dqf_dest);
            assert!(
                cmi_dest + dqf.peak_bytes() <= tight_seq_budget.parallel_total_bytes,
                "live CMI ({cmi_dest}) + sequential parallel DQF ({}) exceeded budget ({})",
                dqf.peak_bytes(),
                tight_seq_budget.parallel_total_bytes
            );
        }
        other => panic!("expected sequential schedule with bounded parallel DQF, got {other:?}"),
    }

    // When live CMI + DQF destination alone exceeds parallel_total_bytes, sequential DQF
    // must not spawn parallel workers.
    let no_room_budget = ReadBudget {
        parallel_total_bytes: cmi_dest + dqf_dest - 1,
        parallel_scratch_bytes: 1024 * 1024,
        serial_slice_peak_bytes: MAX_READ_BYTES,
        max_peak_bytes: MAX_SINGLE_READ_PEAK_BYTES,
    };
    let sched_no_room = plan_cmi_dqf_reads(
        cmi_contig_4m,
        Some(dqf_chunked_1m),
        0,
        1024,
        0,
        1024,
        4,
        no_room_budget,
    )
    .unwrap();
    assert!(matches!(
        sched_no_room,
        PairReadSchedule::Sequential {
            dqf: ReadPlan::Serial { .. },
            ..
        }
    ));
}

#[test]
fn concurrent_tile_spawn_failure_stays_within_budget_without_whole_window_fallback() {
    // 1024 x 2048 big-endian f64 CMI (16 MiB dest) + contiguous u8 DQF (2 MiB dest) under
    // 32 MiB concurrent budget: tile buffers + destinations fit concurrently, while a
    // whole-window f64 fallback would hold 32 MiB + 2 MiB DQF = 34 MiB (> 32 MiB).
    let cmi_big = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let dqf_contig = RegionPlanSpec {
        chunks: None,
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: false,
    };
    let budget_32m = ReadBudget::with_parallel_total(32 * 1024 * 1024);
    let big_sched =
        plan_cmi_dqf_reads(cmi_big, Some(dqf_contig), 0, 1024, 0, 2048, 4, budget_32m).unwrap();
    match &big_sched {
        PairReadSchedule::Concurrent {
            cmi: ReadPlan::Tiles { active_workers, .. },
            dqf: ReadPlan::Serial { .. },
        } => {
            assert!(*active_workers >= 2);
            assert!(
                match &big_sched {
                    PairReadSchedule::Concurrent { cmi, dqf } =>
                        cmi.peak_bytes() + dqf.peak_bytes(),
                    _ => unreachable!(),
                } <= 32 * 1024 * 1024
            );
        }
        other => panic!("expected concurrent Tiles + Serial schedule, got {other:?}"),
    }

    // Scaled-down execution of the exact same Concurrent(Tiles, Serial) topology under spawn
    // limits 0 (outer DQF spawn fails), 1 (DQF spawns, nested CMI tile workers fail), and
    // 2 (partial nested tile workers): zero whole-window reads and exact data assembly.
    let cmi_small = RegionPlanSpec {
        chunks: Some(&[16, 16]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let budget_small = ReadBudget::with_parallel_total(128 * 1024);
    let sched =
        plan_cmi_dqf_reads(cmi_small, Some(dqf_contig), 0, 64, 0, 128, 4, budget_small).unwrap();
    let cc_per_group = match &sched {
        PairReadSchedule::Concurrent {
            cmi: ReadPlan::Tiles { cc_per_group, .. },
            dqf: ReadPlan::Serial { .. },
        } => *cc_per_group,
        other => panic!("expected concurrent scaled Tiles + Serial schedule, got {other:?}"),
    };
    let cell_f64 = |r: usize, c: usize| (r * 1000 + c) as f64;
    let expected_cmi: Vec<f64> = (0..64)
        .flat_map(|r| (0..128).map(move |c| cell_f64(r, c)))
        .collect();
    for limit in [0, 1, 2] {
        let saw_whole_window = AtomicBool::new(false);
        let cmi_calls = AtomicUsize::new(0);
        let (cmi_res, dqf_opt) = with_test_spawn_limit(limit, || {
            execute_cmi_dqf_schedule(
                &sched,
                |plan| {
                    execute_read_plan(plan, 0, 64, 0, 128, |r0, r1, c0, c1| {
                        cmi_calls.fetch_add(1, Ordering::SeqCst);
                        if (r0, r1, c0, c1) == (0, 64, 0, 128) {
                            saw_whole_window.store(true, Ordering::SeqCst);
                        }
                        assert!(r1 - r0 <= 16);
                        assert!(c1 - c0 <= cc_per_group * 16);
                        let mut out = Vec::with_capacity((r1 - r0) * (c1 - c0));
                        for r in r0..r1 {
                            for c in c0..c1 {
                                out.push(cell_f64(r, c));
                            }
                        }
                        Ok(out)
                    })
                },
                |plan, _window| {
                    execute_read_plan(plan, 0, 64, 0, 128, |r0, r1, c0, c1| {
                        Ok(vec![1_u8; (r1 - r0) * (c1 - c0)])
                    })
                },
            )
        });
        assert!(
            !saw_whole_window.load(Ordering::SeqCst),
            "spawn limit={limit} must not fall back to a whole-window CMI read"
        );
        assert!(cmi_calls.load(Ordering::SeqCst) > 1);
        assert_eq!(cmi_res.unwrap(), expected_cmi);
        assert_eq!(dqf_opt.unwrap().len(), 64 * 128);
    }
}

#[test]
fn serial_fallback_enforces_peak_memory_via_raw_full_streaming_and_rejection() {
    let budget = ReadBudget::default_goes();

    // 1-worker host reading an admitted 128 MiB selection (4096 x 4096 big-endian f64):
    // whole-window typed `read_slice` would peak at 256 MiB (> 160 MiB MAX_READ_BYTES).
    // Full-dataset reads (even with 65,536-chunk B-trees or contiguous layouts) must select
    // single-buffer `RawFull` matching the merge base's memory footprint.
    for (chunks, walk) in [
        (Some(&[256_u32, 256][..]), None),
        (Some(&[64_u32, 4][..]), Some(65_536)),
        (None, None),
    ] {
        let plan = plan_region_read(
            RegionPlanSpec {
                chunks,
                full_walk_chunks: walk,
                chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
                elem_size: 8,
                is_full_dataset: true,
            },
            0,
            4096,
            0,
            4096,
            1,
            budget,
        )
        .unwrap();
        assert!(
            matches!(plan, ReadPlan::RawFull { .. }),
            "expected RawFull for full 128 MiB dataset (chunks={chunks:?}), got {plan:?}"
        );
        assert!(plan.peak_bytes() <= MAX_READ_BYTES);
    }

    // Partial 128 MiB crops cannot use `read_raw_bytes()` on a larger file, so a 1-worker
    // host must stream bounded single-worker bands/tiles instead of a 256 MiB `read_slice`.
    let crop_bands = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[256, 256]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 8,
            is_full_dataset: false,
        },
        0,
        4096,
        0,
        4096,
        1,
        budget,
    )
    .unwrap();
    assert!(matches!(
        crop_bands,
        ReadPlan::Bands {
            bands_count: 1,
            peak_bytes,
            ..
        } if peak_bytes <= MAX_READ_BYTES
    ));

    // Wide-strip partial 128 MiB crop (1 strip = 64 MiB logical -> 128 MiB scratch) drops
    // to single-worker streamed tiles.
    let crop_tiles = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[2048, 256]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 8,
            is_full_dataset: false,
        },
        0,
        4096,
        0,
        4096,
        1,
        budget,
    )
    .unwrap();
    assert!(matches!(
        crop_tiles,
        ReadPlan::Tiles {
            active_workers: 1,
            peak_bytes,
            ..
        } if peak_bytes <= MAX_READ_BYTES
    ));

    // Contiguous partial 128 MiB crop streams bounded row strips (cy = 1).
    let crop_contig = plan_region_read(
        RegionPlanSpec {
            chunks: None,
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 8,
            is_full_dataset: false,
        },
        0,
        4096,
        0,
        4096,
        1,
        budget,
    )
    .unwrap();
    assert!(matches!(
        crop_contig,
        ReadPlan::Bands {
            bands_count: 1,
            cy: 1,
            peak_bytes,
            ..
        } if peak_bytes <= MAX_READ_BYTES
    ));

    // Adversarial 160 MiB partial crop with 32 MiB chunks (2048 x 2048 f64): even a single
    // tile requires 2 * 32 + 32 = 96 MiB scratch > 32 MiB headroom above 160 MiB. Must
    // reject cleanly before allocating rather than running a 352 MiB whole-window read.
    let impossible = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[2048, 2048]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 8,
            is_full_dataset: false,
        },
        0,
        8192,
        0,
        2560,
        1,
        budget,
    );
    assert!(impossible.is_err());

    // Execute 1-worker streamed chunked bands, contiguous bands (cy = 1), and tiles on
    // non-origin crops and assert exact assembly and bounded slice calls.
    let cell_val = |r: usize, c: usize| ((r * 97 + c * 13) & 0xffff) as u16;
    let reader = |r0: usize, r1: usize, c0: usize, c1: usize| {
        let mut out = Vec::with_capacity((r1 - r0) * (c1 - c0));
        for r in r0..r1 {
            for c in c0..c1 {
                out.push(cell_val(r, c));
            }
        }
        Ok(out)
    };
    let expected = reader(7, 71, 11, 75).unwrap();
    let tight_serial_budget = ReadBudget {
        parallel_total_bytes: 0,
        parallel_scratch_bytes: 4_096,
        serial_slice_peak_bytes: 12_288,
        max_peak_bytes: 12_288,
    };
    // 64 x 64 u16 = 8,192 B dest; whole-window serial = 16,384 + unit > 12,288 B.
    for (chunks, expected_is_tile) in [
        (Some(&[8_u32, 16][..]), false),
        (Some(&[32_u32, 8][..]), true),
        (None, false),
    ] {
        let plan = plan_region_read(
            RegionPlanSpec {
                chunks,
                full_walk_chunks: None,
                chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
                elem_size: 2,
                is_full_dataset: false,
            },
            7,
            71,
            11,
            75,
            1,
            tight_serial_budget,
        )
        .unwrap();
        if expected_is_tile {
            assert!(matches!(
                plan,
                ReadPlan::Tiles {
                    active_workers: 1,
                    ..
                }
            ));
        } else {
            assert!(matches!(plan, ReadPlan::Bands { bands_count: 1, .. }));
        }
        assert!(plan.peak_bytes() <= tight_serial_budget.max_peak_bytes);
        let calls = AtomicUsize::new(0);
        let got = execute_read_plan(&plan, 7, 71, 11, 75, |r0, r1, c0, c1| {
            calls.fetch_add(1, Ordering::SeqCst);
            assert_ne!((r0, r1, c0, c1), (7, 71, 11, 75));
            reader(r0, r1, c0, c1)
        })
        .unwrap();
        assert!(calls.load(Ordering::SeqCst) > 1);
        assert_eq!(got, expected);
    }

    // Verify TypedData::Raw (big- and little-endian) matches typed GridSamples bit-for-bit
    // through scalar value(), visible/IR LUTs, DqfCheck, and full render_samples_window().
    let ny = 40;
    let nx = 40;
    let vals_i16: Vec<i16> = (0..(ny * nx))
        .map(|i| {
            if i % 37 == 0 {
                32767
            } else {
                ((i as i32 * 53 - 200) % 2000) as i16
            }
        })
        .collect();
    let dqf_u8: Vec<u8> = (0..(ny * nx))
        .map(|i| match i % 11 {
            0 => 2,
            1 => 255,
            2 => 1,
            _ => 0,
        })
        .collect();
    let dqf_i8: Vec<i8> = dqf_u8.iter().map(|&b| b as i8).collect();

    for order in [ByteOrder::BigEndian, ByteOrder::LittleEndian] {
        let raw_i16: Vec<u8> = vals_i16
            .iter()
            .flat_map(|&v| match order {
                ByteOrder::BigEndian => v.to_be_bytes(),
                ByteOrder::LittleEndian => v.to_le_bytes(),
            })
            .collect();
        for (unsigned_attr, kind, visible, scale, offset) in [
            (false, SampleKind::I16(order), false, 0.125, 195.0),
            (true, SampleKind::U16(order), true, 0.0005, 0.0),
        ] {
            let typed = GridSamples {
                data: TypedData::I16(vals_i16.clone()),
                unsigned_attr,
                fill: Some(32767.0),
                scale,
                offset,
            };
            let raw = GridSamples {
                data: TypedData::Raw {
                    bytes: raw_i16.clone(),
                    kind,
                },
                unsigned_attr: false,
                fill: Some(32767.0),
                scale,
                offset,
            };
            for i in 0..(ny * nx) {
                let a = typed.value(i);
                let b = raw.value(i);
                assert_eq!(a.to_bits(), b.to_bits());
            }
            assert_eq!(
                typed.build_visible_lut(100_000),
                raw.build_visible_lut(100_000)
            );
            assert_eq!(
                typed.build_infrared_lut(100_000),
                raw.build_infrared_lut(100_000)
            );

            let dqf_typed = GridSamples {
                data: TypedData::I8(dqf_i8.clone()),
                unsigned_attr: false,
                fill: Some(-1.0),
                scale: 1.0,
                offset: 0.0,
            };
            let dqf_raw = GridSamples {
                data: TypedData::Raw {
                    bytes: dqf_u8.clone(),
                    kind: SampleKind::I8,
                },
                unsigned_attr: false,
                fill: Some(-1.0),
                scale: 1.0,
                offset: 0.0,
            };
            assert_eq!(
                dqf_typed.build_dqf_ok_byte_lut(),
                dqf_raw.build_dqf_ok_byte_lut()
            );
            let chk_typed = DqfCheck::from_opt(Some(&dqf_typed));
            let chk_raw = DqfCheck::from_opt(Some(&dqf_raw));
            for i in 0..(ny * nx) {
                assert_eq!(chk_typed.is_ok(i), chk_raw.is_ok(i));
            }

            // Render via LUT path (total_pixels >= 65_536) and compare pixels bit-for-bit.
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
            let width = 256;
            let height_px = 256;
            let longitude: Vec<_> = (0..width)
                .map(|col| {
                    let lon = bounds.west
                        + (bounds.east - bounds.west) * (col as f64) / ((width - 1) as f64);
                    let lam = (lon - (-75.0)).to_radians();
                    (lam.sin(), lam.cos())
                })
                .collect();
            let grid = RenderGrid {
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
            let want = render_samples_window(
                &typed,
                Some(&dqf_typed),
                None,
                &grid,
                visible,
                width * height_px,
            )
            .unwrap();
            let got = render_samples_window(
                &raw,
                Some(&dqf_raw),
                None,
                &grid,
                visible,
                width * height_px,
            )
            .unwrap();
            assert_eq!(got.2, want.2);
            assert_eq!(got.0, want.0);
        }
    }

    // Also verify U8 DQF fast path and BigEndian F32/F64 through TypedData::Raw.
    let dqf_u8_raw = GridSamples {
        data: TypedData::Raw {
            bytes: vec![0, 1, 2, 255],
            kind: SampleKind::U8,
        },
        unsigned_attr: false,
        fill: Some(255.0),
        scale: 1.0,
        offset: 0.0,
    };
    let dqf_u8_chk = DqfCheck::from_opt(Some(&dqf_u8_raw));
    assert!(matches!(dqf_u8_chk, DqfCheck::U8MaxOne(_)));
    assert!(
        dqf_u8_chk.is_ok(0) && dqf_u8_chk.is_ok(1) && !dqf_u8_chk.is_ok(2) && !dqf_u8_chk.is_ok(3)
    );

    let f32_vals = vec![200.5_f32, 9999.0, 290.25];
    let f32_raw = GridSamples {
        data: TypedData::Raw {
            bytes: f32_vals.iter().flat_map(|v| v.to_be_bytes()).collect(),
            kind: SampleKind::F32(ByteOrder::BigEndian),
        },
        unsigned_attr: false,
        fill: Some(9999.0),
        scale: 1.0,
        offset: 0.0,
    };
    let f32_typed = GridSamples {
        data: TypedData::F32(f32_vals),
        unsigned_attr: false,
        fill: Some(9999.0),
        scale: 1.0,
        offset: 0.0,
    };
    for i in 0..3 {
        assert_eq!(f32_raw.value(i).to_bits(), f32_typed.value(i).to_bits());
    }

    let f64_vals = vec![0.25_f64, -999.0, 1.1];
    let f64_raw = GridSamples {
        data: TypedData::Raw {
            bytes: f64_vals.iter().flat_map(|v| v.to_be_bytes()).collect(),
            kind: SampleKind::F64(ByteOrder::BigEndian),
        },
        unsigned_attr: false,
        fill: Some(-999.0),
        scale: 0.5,
        offset: 0.1,
    };
    let f64_typed = GridSamples {
        data: TypedData::F64(f64_vals),
        unsigned_attr: false,
        fill: Some(-999.0),
        scale: 0.5,
        offset: 0.1,
    };
    for i in 0..3 {
        assert_eq!(f64_raw.value(i).to_bits(), f64_typed.value(i).to_bits());
    }
}

#[test]
fn multi_filter_chunk_scratch_bounds_raw_serial_and_parallel_plans() {
    use hdf5_reader::messages::filter_pipeline::{
        FilterDescription, FILTER_DEFLATE, FILTER_FLETCHER32, FILTER_NBIT, FILTER_SCALEOFFSET,
        FILTER_SHUFFLE, FILTER_SZIP,
    };

    let filter = |id: u16, client_data: Vec<u32>| FilterDescription {
        id,
        name: None,
        client_data,
    };
    let chunk_32m = 32 * 1024 * 1024;

    // Unfiltered and single-stage non-interleaved built-in filters guarantee one buffer.
    assert_eq!(
        chunk_filter_scratch_from_filters(None, chunk_32m),
        ChunkFilterScratch::SingleBuffer
    );
    assert_eq!(
        chunk_filter_scratch_from_filters(Some(&[]), chunk_32m),
        ChunkFilterScratch::SingleBuffer
    );
    for id in [
        FILTER_DEFLATE,
        FILTER_SHUFFLE,
        FILTER_FLETCHER32,
        FILTER_NBIT,
        FILTER_SCALEOFFSET,
    ] {
        assert_eq!(
            chunk_filter_scratch_from_filters(Some(&[filter(id, vec![])]), chunk_32m),
            ChunkFilterScratch::SingleBuffer
        );
    }

    // Standard GOES Shuffle + DEFLATE holds both DEFLATE output and unshuffle output alive.
    let shuffle_deflate = [
        filter(FILTER_SHUFFLE, vec![]),
        filter(FILTER_DEFLATE, vec![4]),
    ];
    assert_eq!(
        chunk_filter_scratch_from_filters(Some(&shuffle_deflate), chunk_32m),
        ChunkFilterScratch::BoundedBytes(chunk_32m * 2)
    );

    // Shuffle + DEFLATE + Fletcher32 holds at least deflate_bound + chunk_32m during DEFLATE.
    let triple = [
        filter(FILTER_SHUFFLE, vec![]),
        filter(FILTER_DEFLATE, vec![4]),
        filter(FILTER_FLETCHER32, vec![]),
    ];
    match chunk_filter_scratch_from_filters(Some(&triple), chunk_32m) {
        ChunkFilterScratch::BoundedBytes(bytes) => assert!(bytes > chunk_32m * 2),
        other => panic!("expected bounded multi-stage scratch, got {other:?}"),
    }

    // Single SZIP: <=16-bit is 1 buffer, 32/64-bit deinterleaves into a second buffer.
    assert_eq!(
        chunk_filter_scratch_from_filters(
            Some(&[filter(FILTER_SZIP, vec![0, 16, 16, 64])]),
            chunk_32m
        ),
        ChunkFilterScratch::SingleBuffer
    );
    assert_eq!(
        chunk_filter_scratch_from_filters(
            Some(&[filter(FILTER_SZIP, vec![0, 16, 32, 64])]),
            chunk_32m
        ),
        ChunkFilterScratch::BoundedBytes(chunk_32m * 2)
    );

    // SZIP before DEFLATE or an unknown filter cannot be tightly bounded -> Unbounded.
    assert_eq!(
        chunk_filter_scratch_from_filters(
            Some(&[
                filter(FILTER_SZIP, vec![0, 16, 16, 64]),
                filter(FILTER_DEFLATE, vec![4]),
            ]),
            chunk_32m,
        ),
        ChunkFilterScratch::Unbounded
    );
    assert_eq!(
        chunk_filter_scratch_from_filters(Some(&[filter(32004, vec![])]), chunk_32m),
        ChunkFilterScratch::Unbounded
    );

    // CodeRabbit example: full 4096 x 5120 f64 (160 MiB) with 2048 x 2048 chunks (32 MiB).
    // Unfiltered RawFull peaks at 192 MiB (admitted); Shuffle+DEFLATE peaks at 224 MiB (rejected).
    let budget = ReadBudget::default_goes();
    let unfiltered = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[2048, 2048]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 8,
            is_full_dataset: true,
        },
        0,
        4096,
        0,
        5120,
        1,
        budget,
    )
    .unwrap();
    assert!(matches!(
        unfiltered,
        ReadPlan::RawFull {
            peak_bytes,
            ..
        } if peak_bytes == MAX_SINGLE_READ_PEAK_BYTES
    ));

    let multi_filtered = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[2048, 2048]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(chunk_32m * 2),
            elem_size: 8,
            is_full_dataset: true,
        },
        0,
        4096,
        0,
        5120,
        1,
        budget,
    );
    assert!(multi_filtered.is_err());

    // Narrow selection into large filtered chunks: 2x chunk scratch must throttle workers.
    // 4 x 1024 f64 (32 KiB dest) spanning 4 rows of 1 x 256? Use 4 chunk rows of 256 x 256 f64
    // (512 KiB chunks -> 1 MiB Shuffle+DEFLATE scratch per worker). With 2.5 MiB scratch budget,
    // 1-buffer would admit 4 workers, while 2-buffer must admit at most 2 workers.
    let narrow_dest = 1024 * 256 * 8; // 2 MiB
    let narrow_scratch_budget = 2_560 * 1024; // 2.5 MiB
    let narrow_budget = ReadBudget {
        parallel_total_bytes: narrow_dest + narrow_scratch_budget,
        parallel_scratch_bytes: narrow_scratch_budget,
        serial_slice_peak_bytes: MAX_READ_BYTES,
        max_peak_bytes: MAX_SINGLE_READ_PEAK_BYTES,
    };
    let filtered_parallel = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[256, 256]),
            full_walk_chunks: None,
            chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(256 * 256 * 8 * 2),
            elem_size: 8,
            is_full_dataset: false,
        },
        0,
        1024,
        0,
        256,
        4,
        narrow_budget,
    )
    .unwrap();
    match filtered_parallel {
        ReadPlan::Serial { .. } => {}
        ReadPlan::Bands {
            bands_count,
            peak_bytes,
            ..
        } => {
            assert!(bands_count <= 2);
            assert!(peak_bytes <= narrow_budget.parallel_total_bytes);
            assert!(peak_bytes - narrow_dest <= narrow_scratch_budget);
        }
        other => panic!("unexpected plan for narrow filtered chunks: {other:?}"),
    }

    // Unbounded filter pipelines must serialize reads (no multi-worker bands/tiles, no Concurrent).
    let unbounded_cmi = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::Unbounded,
        elem_size: 2,
        is_full_dataset: true,
    };
    let normal_dqf = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: true,
    };
    let sched_unbounded = plan_cmi_dqf_reads(
        unbounded_cmi,
        Some(normal_dqf),
        0,
        512,
        0,
        512,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(
        sched_unbounded,
        PairReadSchedule::Sequential {
            cmi: ReadPlan::Serial { .. },
            ..
        }
    ));
}

#[test]
fn sequential_hard_admission_charges_retained_cmi_and_preserves_bounded_dqf() {
    let budget = ReadBudget::default_goes();

    // Single-worker host with a 96 MiB CMI crop (3072 x 4096 f64 = 96 MiB, 256x256 chunks)
    // and a 72 MiB DQF crop (3072 x 3072 f64 = 72 MiB? Same window: 3072 x 4096 f64 CMI = 96 MiB,
    // 3072 x 4096 f32 DQF = 48 MiB -> serial = 96 + chunk). Make CMI f64 (96 MiB) and DQF f64
    // (96 MiB) on a 3072 x 4096 crop: CMI retained = 96 MiB, leaving 96 MiB hard headroom for DQF.
    // DQF crop alone is 96 MiB dest, so CMI + DQF + any scratch exceeds 192 MiB and must NOT
    // sneak past hard admission or silently return CmiOnly.
    let cmi_96m = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let dqf_96m_large_chunks = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let rejected = plan_cmi_dqf_reads(
        cmi_96m,
        Some(dqf_96m_large_chunks),
        0,
        3072,
        0,
        4096,
        1,
        budget,
    );
    assert!(
        rejected.is_err(),
        "96 MiB retained CMI + 96 MiB large-chunk DQF crop must fail hard admission, got {rejected:?}"
    );

    // Same 1-worker host, 3072 x 4096 window: CMI is f64 (96 MiB, 256x256 chunks),
    // DQF is f32 (48 MiB, 2048x2048 = 16 MiB chunks).
    // Whole-window Serial DQF would peak at 2*48 + 16 = 112 MiB, and 96 + 112 = 208 MiB > 192 MiB!
    // Previously `max_peak_bytes` ignored retained CMI and allowed 208 MiB.
    // Now the planner enforces 96 + dqf.peak <= 192 (or DQF-first: dqf.peak <= 192 and 48 + cmi.peak <= 192),
    // choosing DQF-first (peak 112 MiB, then 48 + streamed CMI <= 160 MiB) while still applying DQF!
    let dqf_48m_16m_chunks = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 4,
        is_full_dataset: false,
    };
    let sched = plan_cmi_dqf_reads(
        cmi_96m,
        Some(dqf_48m_16m_chunks),
        0,
        3072,
        0,
        4096,
        1,
        budget,
    )
    .unwrap();
    let cmi_dest = 3072 * 4096 * 8;
    let dqf_dest = 3072 * 4096 * 4;
    match sched {
        PairReadSchedule::Sequential {
            cmi,
            dqf,
            dqf_first,
            dqf_window,
        } => {
            assert_eq!(dqf_window, DqfReadWindow::SameAsCmi);
            assert!(cmi.peak_bytes() <= budget.max_peak_bytes);
            assert!(dqf.peak_bytes() <= budget.max_peak_bytes);
            if dqf_first {
                assert!(
                    dqf.retained_bytes(dqf_dest) + cmi.peak_bytes() <= budget.max_peak_bytes,
                    "DQF-first exceeded hard ceiling"
                );
            } else {
                assert!(
                    cmi.retained_bytes(cmi_dest) + dqf.peak_bytes() <= budget.max_peak_bytes,
                    "CMI-first exceeded hard ceiling"
                );
            }
        }
        other => panic!("expected bounded sequential CMI+DQF schedule, got {other:?}"),
    }

    // Verify DQF-first execution order in `execute_cmi_dqf_schedule`: DQF runs before CMI,
    // and CMI errors drop DQF cleanly.
    let order = std::sync::Mutex::new(Vec::<&'static str>::new());
    let dqf_first_sched = PairReadSchedule::Sequential {
        cmi: ReadPlan::Serial {
            total_elems: 4,
            peak_bytes: 32,
        },
        dqf: ReadPlan::Serial {
            total_elems: 4,
            peak_bytes: 16,
        },
        dqf_first: true,
        dqf_window: DqfReadWindow::SameAsCmi,
    };
    let (cmi_ok, dqf_ok) = execute_cmi_dqf_schedule(
        &dqf_first_sched,
        |_| {
            order.lock().unwrap().push("cmi");
            Ok(vec![1_u16; 4])
        },
        |_, win| {
            assert_eq!(win, DqfReadWindow::SameAsCmi);
            order.lock().unwrap().push("dqf");
            Ok(vec![0_u8; 4])
        },
    );
    assert_eq!(*order.lock().unwrap(), vec!["dqf", "cmi"]);
    assert_eq!(cmi_ok.unwrap(), vec![1_u16; 4]);
    assert_eq!(dqf_ok.unwrap(), vec![0_u8; 4]);

    let (cmi_err, dqf_none) = execute_cmi_dqf_schedule(
        &dqf_first_sched,
        |_| Err::<Vec<u16>, _>("cmi failed".into()),
        |_, _| Ok(vec![0_u8; 4]),
    );
    assert_eq!(cmi_err.unwrap_err(), "cmi failed");
    assert!(dqf_none.is_none());
}

#[test]
fn crop_plan_refusal_retries_full_window_and_preserves_full_grid_dqf_mask() {
    let budget = ReadBudget::default_goes();

    // 1. Finding 4942208056: 4096 x 4096 f64 CMI (128 MiB full) with 2048 x 2048 chunks (32 MiB)
    //    and a large 3800 x 3800 crop (~115.5 MiB). Crop cannot fit Serial (263 MiB) or streamed
    //    tiles (115.5 + 64 + 32 = 211.5 MiB > 192 MiB), while the full grid fits RawFull at 160 MiB.
    let cmi_4k_f64 = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let (win_no_dqf, sched_no_dqf) = plan_cmi_dqf_for_window(
        cmi_4k_f64, None, 4096, 4096, 100, 3900, 100, 3900, 4, budget,
    )
    .unwrap();
    assert_eq!(win_no_dqf, (0, 4096, 0, 4096));
    assert!(matches!(
        sched_no_dqf,
        PairReadSchedule::CmiOnly(ReadPlan::RawFull { peak_bytes, .. })
            if peak_bytes == 160 * 1024 * 1024
    ));

    // Same crop with a small u8 DQF (16 MiB full) also retries full window and keeps DQF!
    let dqf_4k_u8 = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: false,
    };
    let (win_with_dqf, sched_with_dqf) = plan_cmi_dqf_for_window(
        cmi_4k_f64,
        Some(dqf_4k_u8),
        4096,
        4096,
        100,
        3900,
        100,
        3900,
        4,
        budget,
    )
    .unwrap();
    assert_eq!(win_with_dqf, (0, 4096, 0, 4096));
    assert!(matches!(
        sched_with_dqf,
        PairReadSchedule::Sequential {
            cmi: ReadPlan::RawFull { .. },
            dqf_window: DqfReadWindow::SameAsCmi,
            ..
        }
    ));

    // When neither crop nor full window fits (4096 x 5120 f64 = 160 MiB with Shuffle+DEFLATE
    // 2048 x 2048 chunks -> RawFull = 224 MiB > 192 MiB), keep the existing error.
    let cmi_unreadable = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(64 * 1024 * 1024),
        elem_size: 8,
        is_full_dataset: false,
    };
    assert!(plan_cmi_dqf_for_window(
        cmi_unreadable,
        None,
        4096,
        5120,
        100,
        3900,
        100,
        4900,
        4,
        budget,
    )
    .is_err());

    // 2. Architecture Finding #2: Cropped CMI fits (16 MiB full u8, ~14 MiB crop, 256x256 chunks),
    //    while matching DQF crop (3800 x 3800 f64 = ~115.5 MiB, 2048x2048 = 32 MiB chunks) cannot
    //    fit typed or streamed plans, yet full DQF fits RawFull (160 MiB + 14 MiB CMI = 174 MiB).
    //    Must NOT silently drop DQF to CmiOnly — must preserve a bounded full-grid DQF mask!
    let cmi_4k_u8 = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: false,
    };
    let dqf_4k_f64 = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let (win_full_dqf, sched_full_dqf) = plan_cmi_dqf_for_window(
        cmi_4k_u8,
        Some(dqf_4k_f64),
        4096,
        4096,
        100,
        3900,
        100,
        3900,
        1,
        budget,
    )
    .unwrap();
    assert_eq!(win_full_dqf, (100, 3900, 100, 3900));
    match sched_full_dqf {
        PairReadSchedule::Sequential {
            cmi,
            dqf: ReadPlan::RawFull { peak_bytes, .. },
            dqf_first: false,
            dqf_window: DqfReadWindow::FullGrid,
        } => {
            let cmi_crop_dest = 3800 * 3800;
            assert!(cmi.retained_bytes(cmi_crop_dest) + peak_bytes <= budget.max_peak_bytes);
        }
        other => panic!("expected cropped CMI + FullGrid RawFull DQF, got {other:?}"),
    }

    // 3. Contiguous crop expansion must not expand a fitting crop when full CMI + full DQF
    //    would exceed MAX_SINGLE_READ_PEAK_BYTES (4096 x 4096 contiguous f64 CMI + f64 DQF =
    //    256 MiB > 192 MiB, while a 2500 x 2500 crop = 50 MiB + 50 MiB fits cleanly).
    assert!(!should_expand_contiguous_crop(
        true,
        8,
        Some(8),
        4096,
        4096,
        500,
        3000,
        500,
        3000,
    ));
    let contig_f64 = RegionPlanSpec {
        chunks: None,
        full_walk_chunks: None,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let (contig_win, contig_sched) = plan_goes_render_window(
        contig_f64,
        Some(contig_f64),
        true,
        4096,
        4096,
        500,
        3000,
        500,
        3000,
        4,
        budget,
    )
    .unwrap();
    assert_eq!(contig_win, (500, 3000, 500, 3000));
    assert!(matches!(contig_sched, PairReadSchedule::Sequential { .. }));

    // 4. Verify rendering cropped CMI with a full-grid DQF (dqf_full_nx = Some(nx)) matches
    //    full-grid CMI + full-grid DQF bit-for-bit and excludes every flagged pixel.
    let ny = 128;
    let nx = 128;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let full_cmi: Vec<i16> = (0..(ny * nx))
        .map(|i| ((i * 41 + 7) % 1000) as i16)
        .collect();
    let full_dqf: Vec<u8> = (0..(ny * nx))
        .map(|i| if i % 7 == 0 { 2 } else { 0 })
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
    let width = 48;
    let height_px = 48;
    let longitude: Vec<_> = (0..width)
        .map(|col| {
            let lon =
                bounds.west + (bounds.east - bounds.west) * (col as f64) / ((width - 1) as f64);
            let lam = (lon - (-75.0)).to_radians();
            (lam.sin(), lam.cos())
        })
        .collect();
    let (y0, y1, x0, x1) = (10, 118, 12, 116);
    let sub_ny = y1 - y0;
    let sub_nx = x1 - x0;
    let mut crop_cmi = Vec::with_capacity(sub_ny * sub_nx);
    for r in y0..y1 {
        crop_cmi.extend_from_slice(&full_cmi[r * nx + x0..r * nx + x1]);
    }
    let full_cmi_samples = GridSamples {
        data: TypedData::I16(full_cmi),
        unsigned_attr: true,
        fill: Some(32767.0),
        scale: 0.001,
        offset: 0.0,
    };
    let crop_cmi_samples = GridSamples {
        data: TypedData::I16(crop_cmi),
        unsigned_attr: true,
        fill: Some(32767.0),
        scale: 0.001,
        offset: 0.0,
    };
    let full_dqf_samples = GridSamples {
        data: TypedData::Raw {
            bytes: full_dqf,
            kind: SampleKind::U8,
        },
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
    let want = render_samples_window(
        &full_cmi_samples,
        Some(&full_dqf_samples),
        None,
        &full_grid,
        true,
        width * height_px,
    )
    .unwrap();
    let got = render_samples_window(
        &crop_cmi_samples,
        Some(&full_dqf_samples),
        Some(nx),
        &crop_grid,
        true,
        width * height_px,
    )
    .unwrap();
    let unmasked = render_samples_window(
        &crop_cmi_samples,
        None,
        None,
        &crop_grid,
        true,
        width * height_px,
    )
    .unwrap();
    assert!(want.2 > 0);
    assert!(
        want.2 < unmasked.2,
        "fixture must contain flagged DQF pixels"
    );
    assert_eq!(got.2, want.2);
    assert_eq!(got.0, want.0);
}
