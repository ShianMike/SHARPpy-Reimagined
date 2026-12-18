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
            chunk_index: ChunkIndexProfile::SyntheticNoIndex,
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
            chunk_index: ChunkIndexProfile::SyntheticNoIndex,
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
            chunk_index: ChunkIndexProfile::direct(),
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
            chunk_index: ChunkIndexProfile::SyntheticNoIndex,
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
            chunk_index: ChunkIndexProfile::full_walk(65_536),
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

    // Direct-lookup index (FixedArray / Implicit / SingleChunk) keeps splitting.
    let direct_plan = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[64, 4]),
            chunk_index: ChunkIndexProfile::direct(),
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
            chunk_index: ChunkIndexProfile::full_walk(84),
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
            chunk_index: ChunkIndexProfile::full_walk(322),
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
            chunk_index: ChunkIndexProfile::full_walk(576),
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

    // Tile path bounds both total full-index walks and per-worker B-tree index working sets:
    // 1 x 2048 with 1x1 chunks (2,048 chunks) caps total_items to MAX_FULL_INDEX_WALK_RECORDS / 2048 = 8
    // when scratch allows the 2,048-chunk index working set, and falls back to Serial under a tiny
    // 4 KiB scratch budget that cannot cover concurrent index traversals.
    let tile_capped = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[1, 1]),
            chunk_index: ChunkIndexProfile::full_walk(2048),
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 1,
            is_full_dataset: true,
        },
        0,
        1,
        0,
        2048,
        4,
        ReadBudget::with_parallel_total(2048 + 512 * 1024),
    )
    .unwrap();
    match tile_capped {
        ReadPlan::Tiles { total_items, .. } => {
            assert!(total_items * 2048 <= MAX_FULL_INDEX_WALK_RECORDS);
            assert!(total_items >= 2);
        }
        other => panic!("expected capped tile plan, got {other:?}"),
    }

    let tile_index_throttled = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[1, 1]),
            chunk_index: ChunkIndexProfile::full_walk(2048),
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
    assert!(matches!(tile_index_throttled, ReadPlan::Serial { .. }));

    let tile_serial = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[1, 1]),
            chunk_index: ChunkIndexProfile::full_walk(16_384),
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 1,
            is_full_dataset: true,
        },
        0,
        1,
        0,
        2048,
        4,
        ReadBudget::with_parallel_total(2048 + 512 * 1024),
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

    // Under fail-closed DQF admission, an oversized present DQF (8192 x 8192 f64 = 512 MiB > 160 MiB)
    // is refused rather than discarded, so contiguous crop expansion skips full-grid expansion when
    // full DQF exceeds 160 MiB, while absent/unsupported DQF (`None`) still expands cleanly.
    assert!(!should_expand_contiguous_crop(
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
    assert!(should_expand_contiguous_crop(
        true, 1, None, 8192, 8192, 1000, 6000, 1000, 6000,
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
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 4,
        is_full_dataset: true,
    };
    let dqf_f32 = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        chunk_index: ChunkIndexProfile::direct(),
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
        chunk_index: ChunkIndexProfile::direct(),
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
            chunk_index: ChunkIndexProfile::full_walk(walk_chunks),
            chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(226 * 226 * 2 * 2),
            elem_size: 2,
            is_full_dataset: true,
        };
        let dqf_spec = RegionPlanSpec {
            chunks: Some(&[226, 226]),
            chunk_index: ChunkIndexProfile::full_walk(walk_chunks),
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
        chunk_index: ChunkIndexProfile::full_walk(84),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 2,
        is_full_dataset: true,
    };
    let goes_dqf_contig = RegionPlanSpec {
        chunks: None,
        chunk_index: ChunkIndexProfile::direct(),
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

    // Oversized DQF (> 160 MiB) must fail closed with DQF_ADMISSION_REFUSED_PREFIX instead of
    // silently returning CmiOnly, while genuinely absent/unsupported DQF still returns CmiOnly.
    let cmi_u8_8k = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: true,
    };
    let dqf_f32_8k = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 4,
        is_full_dataset: true,
    };
    let oversized_err = plan_cmi_dqf_reads(
        cmi_u8_8k,
        Some(dqf_f32_8k),
        0,
        8192,
        0,
        8192,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap_err();
    assert!(
        oversized_err.starts_with(DQF_ADMISSION_REFUSED_PREFIX),
        "expected DQF admission refusal prefix, got {oversized_err:?}"
    );
    assert!(
        oversized_err.starts_with("GOES DQF quality mask admission refused: "),
        "expected documented DQF admission refusal prefix, got {oversized_err:?}"
    );
    assert!(
        oversized_err.contains("exceeds safety limit"),
        "expected size-limit detail in DQF refusal, got {oversized_err:?}"
    );

    let sched_cmi_only = plan_cmi_dqf_reads(
        cmi_u8_8k,
        None,
        0,
        8192,
        0,
        8192,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(sched_cmi_only, PairReadSchedule::CmiOnly(_)));

    // 4096 x 6144 U8 CMI (24 MiB) + F64 DQF (192 MiB > 160 MiB): must refuse across direct,
    // window, and streamed planners instead of treating oversized DQF as absent.
    let cmi_u8_4k6k = RegionPlanSpec {
        chunks: Some(&[512, 512]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: true,
    };
    let dqf_f64_4k6k = RegionPlanSpec {
        chunks: Some(&[512, 512]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: true,
    };
    let err_4k6k = plan_cmi_dqf_reads(
        cmi_u8_4k6k,
        Some(dqf_f64_4k6k),
        0,
        4096,
        0,
        6144,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap_err();
    assert!(err_4k6k.starts_with(DQF_ADMISSION_REFUSED_PREFIX));
    let err_win_4k6k = plan_goes_render_window_with_full_specs(
        cmi_u8_4k6k,
        cmi_u8_4k6k,
        Some(dqf_f64_4k6k),
        Some(dqf_f64_4k6k),
        false,
        4096,
        6144,
        0,
        4096,
        0,
        6144,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap_err();
    assert!(err_win_4k6k.starts_with(DQF_ADMISSION_REFUSED_PREFIX));
    let err_stream_4k6k = plan_streamed_cmi_render_with_full_specs(
        cmi_u8_4k6k,
        cmi_u8_4k6k,
        Some(dqf_f64_4k6k),
        Some(dqf_f64_4k6k),
        4096,
        6144,
        0,
        4096,
        0,
        6144,
        256 * 256 * 2,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap_err();
    assert!(err_stream_4k6k.starts_with(DQF_ADMISSION_REFUSED_PREFIX));

    // Large contiguous crop where crop DQF exceeds 160 MiB (5000 x 5000, crop [0..4200, 0..5000]
    // = 168,000,000 B > 160 MiB) and full DQF is omitted: must NOT bypass crop DQF via contiguous
    // full expansion!
    let cmi_contig_crop = RegionPlanSpec {
        chunks: None,
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: false,
    };
    let dqf_contig_crop = RegionPlanSpec {
        chunks: None,
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let err_crop_expand = plan_goes_render_window_with_full_specs(
        cmi_contig_crop,
        cmi_u8_4k6k,
        Some(dqf_contig_crop),
        None,
        true,
        5000,
        5000,
        0,
        4200,
        0,
        5000,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap_err();
    assert!(err_crop_expand.starts_with(DQF_ADMISSION_REFUSED_PREFIX));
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
            chunk_index: ChunkIndexProfile::direct(),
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
            chunk_index: ChunkIndexProfile::direct(),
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
            retained_index_bytes: 0,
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
                    if std::time::Instant::now() >= deadline {
                        guard.timed_out = true;
                        done.store(true, Ordering::Release);
                        cvar.notify_all();
                    } else {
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
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 2,
        is_full_dataset: true,
    };
    let dqf_u8 = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        chunk_index: ChunkIndexProfile::direct(),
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
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 4,
        is_full_dataset: false,
    };
    let dqf_chunked_1m = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        chunk_index: ChunkIndexProfile::direct(),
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
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let dqf_contig = RegionPlanSpec {
        chunks: None,
        chunk_index: ChunkIndexProfile::direct(),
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
        chunk_index: ChunkIndexProfile::direct(),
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
    for (chunks, chunk_index) in [
        (Some(&[256_u32, 256][..]), ChunkIndexProfile::direct()),
        (Some(&[64_u32, 4][..]), ChunkIndexProfile::full_walk(65_536)),
        (None, ChunkIndexProfile::direct()),
    ] {
        let plan = plan_region_read(
            RegionPlanSpec {
                chunks,
                chunk_index,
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
            chunk_index: ChunkIndexProfile::direct(),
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
            chunk_index: ChunkIndexProfile::direct(),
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
            chunk_index: ChunkIndexProfile::direct(),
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
            chunk_index: ChunkIndexProfile::direct(),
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
                chunk_index: ChunkIndexProfile::SyntheticNoIndex,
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

    // Single SZIP: <=16-bit holds 1 output buffer plus `blocks_per_rsi * pixels_per_block * 4`
    // bytes of `u32` scanline workspace; 32/64-bit drops that workspace before allocating its
    // second `deinterleave` output buffer (`max(chunk + workspace, chunk * 2)`).
    assert_eq!(
        chunk_filter_scratch_from_filters(
            Some(&[filter(FILTER_SZIP, vec![0, 16, 16, 64])]),
            chunk_32m
        ),
        ChunkFilterScratch::BoundedBytes(chunk_32m + 64 * std::mem::size_of::<u32>())
    );
    assert_eq!(
        chunk_filter_scratch_from_filters(
            Some(&[filter(FILTER_SZIP, vec![0, 16, 32, 64])]),
            chunk_32m
        ),
        ChunkFilterScratch::BoundedBytes(chunk_32m * 2)
    );
    // When 32-bit SZIP's scanline workspace (`512 * 4 = 2,048` B) exceeds a second `256`-byte
    // chunk buffer, `max(256 + 2_048, 256 * 2)` charges the `2,304`-byte decode phase without
    // double-counting `deinterleave`.
    assert_eq!(
        chunk_filter_scratch_from_filters(Some(&[filter(FILTER_SZIP, vec![0, 16, 32, 512])]), 256),
        ChunkFilterScratch::BoundedBytes(256 + 512 * std::mem::size_of::<u32>())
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
    // Without index overhead, unfiltered RawFull peaks at exactly 192 MiB (admitted) while
    // Shuffle+DEFLATE peaks at 224 MiB (rejected); with real Direct index accounting, the 6-chunk
    // retained index pushes 160 MiB + 32 MiB + 416 B past 192 MiB while 4095 x 5120 fits cleanly.
    let budget = ReadBudget::default_goes();
    let unfiltered = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[2048, 2048]),
            chunk_index: ChunkIndexProfile::SyntheticNoIndex,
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

    let unfiltered_with_index_over_ceiling = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[2048, 2048]),
            chunk_index: ChunkIndexProfile::direct(),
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
    );
    assert!(unfiltered_with_index_over_ceiling.is_err());

    let unfiltered_with_index_in_ceiling = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[2048, 2048]),
            chunk_index: ChunkIndexProfile::direct(),
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 8,
            is_full_dataset: true,
        },
        0,
        4095,
        0,
        5120,
        1,
        budget,
    )
    .unwrap();
    assert!(matches!(
        unfiltered_with_index_in_ceiling,
        ReadPlan::RawFull { peak_bytes, .. } if peak_bytes <= MAX_SINGLE_READ_PEAK_BYTES
    ));

    let multi_filtered = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[2048, 2048]),
            chunk_index: ChunkIndexProfile::direct(),
            chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(chunk_32m * 2),
            elem_size: 8,
            is_full_dataset: true,
        },
        0,
        4095,
        0,
        5120,
        1,
        budget,
    );
    assert!(multi_filtered.is_err());

    // Narrow selection into filtered chunks: use a 3.5 MiB scratch budget that distinguishes
    // 1-buffer filter scratch (~1.5 MiB/worker -> 2-worker Bands) from 2-buffer Shuffle+DEFLATE
    // scratch (~2.0 MiB/worker -> throttled to Serial).
    let narrow_dest = 1024 * 256 * 8; // 2 MiB
    let narrow_scratch_budget = 3_584 * 1024; // 3.5 MiB
    let narrow_budget = ReadBudget {
        parallel_total_bytes: narrow_dest + narrow_scratch_budget,
        parallel_scratch_bytes: narrow_scratch_budget,
        serial_slice_peak_bytes: MAX_READ_BYTES,
        max_peak_bytes: MAX_SINGLE_READ_PEAK_BYTES,
    };
    let single_buffer_parallel = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[256, 256]),
            chunk_index: ChunkIndexProfile::direct(),
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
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
    match single_buffer_parallel {
        ReadPlan::Bands {
            bands_count,
            peak_bytes,
            ..
        } => {
            assert_eq!(bands_count, 2);
            assert!(peak_bytes <= narrow_budget.parallel_total_bytes);
            assert!(peak_bytes - narrow_dest <= narrow_scratch_budget);
        }
        other => panic!("expected 2-worker Bands for 1-buffer filter scratch, got {other:?}"),
    }

    let filtered_parallel = plan_region_read(
        RegionPlanSpec {
            chunks: Some(&[256, 256]),
            chunk_index: ChunkIndexProfile::direct(),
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
    assert!(
        matches!(filtered_parallel, ReadPlan::Serial { .. }),
        "2-buffer filter scratch must throttle 3.5 MiB scratch budget to Serial, got {filtered_parallel:?}"
    );

    // Unbounded filter pipelines (e.g. SZIP followed by DEFLATE, where `hdf5-reader` removes the
    // output stage limit and can pre-reserve >1000x compressed input) must be rejected rather
    // than admitted under a 3x chunk heuristic.
    let unbounded_cmi = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::Unbounded,
        elem_size: 2,
        is_full_dataset: true,
    };
    let normal_dqf = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: true,
    };
    let unbounded_dqf = RegionPlanSpec {
        chunk_filter_scratch: ChunkFilterScratch::Unbounded,
        ..normal_dqf
    };
    assert!(
        plan_region_read(unbounded_cmi, 0, 512, 0, 512, 4, ReadBudget::default_goes()).is_err()
    );
    assert!(plan_cmi_dqf_reads(
        unbounded_cmi,
        Some(normal_dqf),
        0,
        512,
        0,
        512,
        4,
        ReadBudget::default_goes(),
    )
    .is_err());
    assert!(plan_cmi_dqf_for_window(
        normal_dqf,
        Some(unbounded_dqf),
        512,
        512,
        0,
        512,
        0,
        512,
        4,
        ReadBudget::default_goes(),
    )
    .is_err());
    assert!(plan_streamed_cmi_render(
        normal_dqf,
        Some(unbounded_dqf),
        512,
        512,
        0,
        512,
        0,
        512,
        4096,
        4,
        ReadBudget::default_goes(),
    )
    .is_err());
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
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let dqf_96m_large_chunks = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        chunk_index: ChunkIndexProfile::direct(),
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
        chunk_index: ChunkIndexProfile::direct(),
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
            retained_index_bytes: 0,
        },
        dqf: ReadPlan::Serial {
            total_elems: 4,
            peak_bytes: 16,
            retained_index_bytes: 0,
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
        chunk_index: ChunkIndexProfile::direct(),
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
            if peak_bytes > 160 * 1024 * 1024 && peak_bytes <= MAX_SINGLE_READ_PEAK_BYTES
    ));

    // Same crop with a small u8 DQF (16 MiB full) also retries full window and keeps DQF!
    let dqf_4k_u8 = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        chunk_index: ChunkIndexProfile::direct(),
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
        chunk_index: ChunkIndexProfile::direct(),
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
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: false,
    };
    let dqf_4k_f64 = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        chunk_index: ChunkIndexProfile::direct(),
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
        chunk_index: ChunkIndexProfile::direct(),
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

#[allow(clippy::too_many_arguments)]
fn build_test_goes_hdf5(
    x_axis: &[f64],
    y_axis: &[f64],
    cmi: &[i16],
    dqf: Option<&[u8]>,
    chunk_dims: Option<(u32, u32)>,
    lon_origin: f64,
    sweep: &str,
) -> Vec<u8> {
    use hdf5_reader::checksum::jenkins_lookup3;
    use hdf5_reader::superblock::HDF5_MAGIC;

    let nx = x_axis.len();
    let ny = y_axis.len();
    assert_eq!(cmi.len(), ny * nx);
    if let Some(d) = dqf {
        assert_eq!(d.len(), ny * nx);
    }

    let pad8 = |bytes: &[u8]| -> Vec<u8> {
        let mut out = bytes.to_vec();
        out.resize((bytes.len() + 7) & !7, 0);
        out
    };
    let ohdr_msg = |msg_type: u8, payload: &[u8]| -> Vec<u8> {
        let mut m = Vec::with_capacity(4 + payload.len());
        m.push(msg_type);
        m.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        m.push(0);
        m.extend_from_slice(payload);
        m
    };
    let build_ohdr = |msgs: &[Vec<u8>]| -> Vec<u8> {
        let body_len: usize = msgs.iter().map(Vec::len).sum();
        let mut out = Vec::with_capacity(10 + body_len + 4);
        out.extend_from_slice(b"OHDR");
        out.push(2);
        out.push(0x02);
        out.extend_from_slice(&(body_len as u32).to_le_bytes());
        for m in msgs {
            out.extend_from_slice(m);
        }
        let csum = jenkins_lookup3(&out);
        out.extend_from_slice(&csum.to_le_bytes());
        out
    };
    let ds_bytes = |dims: &[u64]| -> Vec<u8> {
        let mut b = vec![1, dims.len() as u8, 0, 0, 0, 0, 0, 0];
        for &d in dims {
            b.extend_from_slice(&d.to_le_bytes());
        }
        b
    };
    let dt_f64 = || -> Vec<u8> {
        let mut b = Vec::with_capacity(20);
        b.extend_from_slice(&(1_u32 | (1 << 4) | (0x20 << 8)).to_le_bytes());
        b.extend_from_slice(&8_u32.to_le_bytes());
        b.extend_from_slice(&0_u16.to_le_bytes());
        b.extend_from_slice(&64_u16.to_le_bytes());
        b.extend_from_slice(&[52, 11, 0, 52]);
        b.extend_from_slice(&1023_u32.to_le_bytes());
        b
    };
    let dt_int = |size: u8, signed: bool| -> Vec<u8> {
        let mut b = Vec::with_capacity(12);
        let flags = if signed { 0x08_u32 } else { 0 };
        b.extend_from_slice(&((1 << 4) | (flags << 8)).to_le_bytes());
        b.extend_from_slice(&(size as u32).to_le_bytes());
        b.extend_from_slice(&0_u16.to_le_bytes());
        b.extend_from_slice(&((size as u16) * 8).to_le_bytes());
        b
    };
    let dt_str = |len: usize| -> Vec<u8> {
        let mut b = Vec::with_capacity(8);
        b.extend_from_slice(&(3_u32 | (1 << 4)).to_le_bytes());
        b.extend_from_slice(&(len as u32).to_le_bytes());
        b
    };
    let attr_msg = |name: &str, dt: &[u8], raw_val: &[u8]| -> Vec<u8> {
        let ds = ds_bytes(&[]);
        let mut p = Vec::new();
        p.push(1);
        p.push(0);
        p.extend_from_slice(&(name.len() as u16).to_le_bytes());
        p.extend_from_slice(&(dt.len() as u16).to_le_bytes());
        p.extend_from_slice(&(ds.len() as u16).to_le_bytes());
        p.extend_from_slice(&pad8(name.as_bytes()));
        p.extend_from_slice(&pad8(dt));
        p.extend_from_slice(&pad8(&ds));
        p.extend_from_slice(raw_val);
        ohdr_msg(0x0C, &p)
    };
    let link_msg = |name: &str, addr: u64| -> Vec<u8> {
        let mut p = Vec::with_capacity(3 + name.len() + 8);
        p.push(1);
        p.push(0);
        p.push(name.len() as u8);
        p.extend_from_slice(name.as_bytes());
        p.extend_from_slice(&addr.to_le_bytes());
        ohdr_msg(0x06, &p)
    };
    let layout_contig = |addr: u64, size: usize| -> Vec<u8> {
        let mut p = vec![4, 1];
        p.extend_from_slice(&addr.to_le_bytes());
        p.extend_from_slice(&(size as u64).to_le_bytes());
        ohdr_msg(0x08, &p)
    };
    let layout_implicit_2d = |cy: u32, cx: u32, addr: u64| -> Vec<u8> {
        let mut p = vec![4, 2, 0, 2, 4];
        p.extend_from_slice(&cy.to_le_bytes());
        p.extend_from_slice(&cx.to_le_bytes());
        p.push(2);
        p.extend_from_slice(&addr.to_le_bytes());
        ohdr_msg(0x08, &p)
    };

    let mut file = vec![0_u8; 48];
    let push_blob = |buf: &mut Vec<u8>, bytes: &[u8]| -> u64 {
        buf.resize((buf.len() + 7) & !7, 0);
        let addr = buf.len() as u64;
        buf.extend_from_slice(bytes);
        addr
    };

    let x_raw: Vec<u8> = x_axis.iter().flat_map(|v| v.to_le_bytes()).collect();
    let y_raw: Vec<u8> = y_axis.iter().flat_map(|v| v.to_le_bytes()).collect();
    let x_data_addr = push_blob(&mut file, &x_raw);
    let y_data_addr = push_blob(&mut file, &y_raw);
    let proj_data_addr = push_blob(&mut file, &0_i32.to_le_bytes());

    let cmi_bytes = if let Some((cy, cx)) = chunk_dims {
        let cy_u = cy as usize;
        let cx_u = cx as usize;
        let n_cr = ny.div_ceil(cy_u);
        let n_cc = nx.div_ceil(cx_u);
        let mut out = Vec::with_capacity(n_cr * n_cc * cy_u * cx_u * 2);
        for cr in 0..n_cr {
            for cc in 0..n_cc {
                for lr in 0..cy_u {
                    for lc in 0..cx_u {
                        let r = cr * cy_u + lr;
                        let c = cc * cx_u + lc;
                        let v = if r < ny && c < nx { cmi[r * nx + c] } else { 0 };
                        out.extend_from_slice(&v.to_le_bytes());
                    }
                }
            }
        }
        out
    } else {
        cmi.iter().flat_map(|v| v.to_le_bytes()).collect()
    };
    let cmi_data_addr = push_blob(&mut file, &cmi_bytes);

    let dqf_data_addr = dqf.map(|d| {
        let d_bytes = if let Some((cy, cx)) = chunk_dims {
            let cy_u = cy as usize;
            let cx_u = cx as usize;
            let n_cr = ny.div_ceil(cy_u);
            let n_cc = nx.div_ceil(cx_u);
            let mut out = Vec::with_capacity(n_cr * n_cc * cy_u * cx_u);
            for cr in 0..n_cr {
                for cc in 0..n_cc {
                    for lr in 0..cy_u {
                        for lc in 0..cx_u {
                            let r = cr * cy_u + lr;
                            let c = cc * cx_u + lc;
                            out.push(if r < ny && c < nx { d[r * nx + c] } else { 255 });
                        }
                    }
                }
            }
            out
        } else {
            d.to_vec()
        };
        push_blob(&mut file, &d_bytes)
    });

    let f64_dt = dt_f64();
    let x_ohdr = build_ohdr(&[
        ohdr_msg(0x01, &ds_bytes(&[nx as u64])),
        ohdr_msg(0x03, &f64_dt),
        layout_contig(x_data_addr, x_raw.len()),
    ]);
    let x_addr = push_blob(&mut file, &x_ohdr);

    let y_ohdr = build_ohdr(&[
        ohdr_msg(0x01, &ds_bytes(&[ny as u64])),
        ohdr_msg(0x03, &f64_dt),
        layout_contig(y_data_addr, y_raw.len()),
    ]);
    let y_addr = push_blob(&mut file, &y_ohdr);

    let proj_ohdr = build_ohdr(&[
        ohdr_msg(0x01, &ds_bytes(&[])),
        ohdr_msg(0x03, &dt_int(4, true)),
        layout_contig(proj_data_addr, 4),
        attr_msg(
            "perspective_point_height",
            &f64_dt,
            &35_786_023.0_f64.to_le_bytes(),
        ),
        attr_msg(
            "longitude_of_projection_origin",
            &f64_dt,
            &lon_origin.to_le_bytes(),
        ),
        attr_msg("sweep_angle_axis", &dt_str(sweep.len()), sweep.as_bytes()),
        attr_msg("semi_major_axis", &f64_dt, &6_378_137.0_f64.to_le_bytes()),
        attr_msg(
            "semi_minor_axis",
            &f64_dt,
            &6_356_752.314_14_f64.to_le_bytes(),
        ),
    ]);
    let proj_addr = push_blob(&mut file, &proj_ohdr);

    let i16_dt = dt_int(2, true);
    let cmi_layout = match chunk_dims {
        Some((cy, cx)) => layout_implicit_2d(cy, cx, cmi_data_addr),
        None => layout_contig(cmi_data_addr, cmi_bytes.len()),
    };
    let cmi_ohdr = build_ohdr(&[
        ohdr_msg(0x01, &ds_bytes(&[ny as u64, nx as u64])),
        ohdr_msg(0x03, &i16_dt),
        cmi_layout,
        attr_msg("_FillValue", &i16_dt, &32767_i16.to_le_bytes()),
        attr_msg("scale_factor", &f64_dt, &0.001_f64.to_le_bytes()),
        attr_msg("add_offset", &f64_dt, &0.0_f64.to_le_bytes()),
    ]);
    let cmi_addr = push_blob(&mut file, &cmi_ohdr);

    let mut root_links = vec![
        link_msg("x", x_addr),
        link_msg("y", y_addr),
        link_msg("goes_imager_projection", proj_addr),
        link_msg("CMI", cmi_addr),
    ];

    if let Some(d_addr) = dqf_data_addr {
        let u8_dt = dt_int(1, false);
        let dqf_layout = match chunk_dims {
            Some((cy, cx)) => layout_implicit_2d(cy, cx, d_addr),
            None => layout_contig(d_addr, ny * nx),
        };
        let dqf_ohdr = build_ohdr(&[
            ohdr_msg(0x01, &ds_bytes(&[ny as u64, nx as u64])),
            ohdr_msg(0x03, &u8_dt),
            dqf_layout,
            attr_msg("_FillValue", &u8_dt, &[255_u8]),
        ]);
        let dqf_ohdr_addr = push_blob(&mut file, &dqf_ohdr);
        root_links.push(link_msg("DQF", dqf_ohdr_addr));
    }

    let root_ohdr = build_ohdr(&root_links);
    let root_addr = push_blob(&mut file, &root_ohdr);

    let total_len = file.len() as u64;
    let mut sb = Vec::with_capacity(48);
    sb.extend_from_slice(&HDF5_MAGIC);
    sb.extend_from_slice(&[2, 8, 8, 0]);
    sb.extend_from_slice(&0_u64.to_le_bytes());
    sb.extend_from_slice(&u64::MAX.to_le_bytes());
    sb.extend_from_slice(&total_len.to_le_bytes());
    sb.extend_from_slice(&root_addr.to_le_bytes());
    let sb_csum = jenkins_lookup3(&sb);
    sb.extend_from_slice(&sb_csum.to_le_bytes());
    file[..48].copy_from_slice(&sb);
    file
}

#[test]
fn large_cmi_dqf_pairs_fit_peak_limit_via_compact_bitmask_and_streamed_cmi() {
    let budget = ReadBudget::default_goes();

    // 1. Two full-sector 128 MiB grids (4096 x 4096 f64 CMI + 4096 x 4096 f64 DQF with 2048 x 2048
    //    = 32 MiB chunks) exceed 192 MiB if both GridSamples are retained simultaneously, so
    //    `plan_cmi_dqf_reads` rejects simultaneous retention while `plan_cmi_dqf_for_window` and
    //    `plan_goes_render_window` admit the pair via `PairReadSchedule::CompactDqf`.
    let full_128m_f64 = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: true,
    };
    assert!(plan_cmi_dqf_reads(
        full_128m_f64,
        Some(full_128m_f64),
        0,
        4096,
        0,
        4096,
        4,
        budget
    )
    .is_err());
    let (win, sched) = plan_goes_render_window(
        full_128m_f64,
        Some(full_128m_f64),
        false,
        4096,
        4096,
        0,
        4096,
        0,
        4096,
        4,
        budget,
    )
    .unwrap();
    assert_eq!(win, (0, 4096, 0, 4096));
    match sched {
        PairReadSchedule::CompactDqf {
            cmi,
            dqf,
            dqf_window,
        } => {
            assert_eq!(dqf_window, DqfReadWindow::SameAsCmi);
            assert_eq!(dqf.bitmask_bytes(), 2 * 1024 * 1024);
            assert!(dqf.peak_bytes() <= MAX_SINGLE_READ_PEAK_BYTES);
            assert!(
                dqf.retained_after_drop_bytes() + cmi.peak_bytes() <= MAX_SINGLE_READ_PEAK_BYTES,
                "retained 1-bit DQF mask + CMI peak must stay <= 192 MiB"
            );
        }
        other => panic!("expected CompactDqf schedule for two 128 MiB grids, got {other:?}"),
    }

    // Partial crop of two 96 MiB selections (3072 x 4096 f64, 256x256 CMI chunks, 2048x2048 DQF
    // chunks) also succeeds via tiled DQF bitmask reduction (`DqfMaskPlan::Tiled`) without needing
    // a full-dataset read.
    let cmi_96m = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let dqf_96m_large = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let (crop_win, crop_sched) = plan_cmi_dqf_for_window(
        cmi_96m,
        Some(dqf_96m_large),
        8192,
        8192,
        0,
        3072,
        0,
        4096,
        1,
        budget,
    )
    .unwrap();
    assert_eq!(crop_win, (0, 3072, 0, 4096));
    match crop_sched {
        PairReadSchedule::CompactDqf { cmi, dqf, .. } => {
            assert!(matches!(dqf, DqfMaskPlan::Tiled { .. }));
            assert!(dqf.peak_bytes() <= MAX_SINGLE_READ_PEAK_BYTES);
            assert!(
                dqf.retained_after_drop_bytes() + cmi.peak_bytes() <= MAX_SINGLE_READ_PEAK_BYTES
            );
        }
        other => panic!("expected tiled CompactDqf schedule for 96 MiB crop pair, got {other:?}"),
    }

    // 2. Two maximum 160 MiB datasets (4096 x 5120 f64) with maximum 32 MiB (2048 x 2048)
    //    Shuffle + DEFLATE chunks (`BoundedBytes(64 MiB)`) and a 4M-pixel RGBA output buffer
    //    (16 MB) cannot hold a whole CMI grid plus DqfBitmask within 192 MiB, yet succeed cleanly
    //    through `plan_streamed_cmi_render` with total peak well below 192 MiB.
    let max_160m_filtered = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(64 * 1024 * 1024),
        elem_size: 8,
        is_full_dataset: true,
    };
    assert!(plan_cmi_dqf_for_window(
        max_160m_filtered,
        Some(max_160m_filtered),
        4096,
        5120,
        0,
        4096,
        0,
        5120,
        4,
        budget,
    )
    .is_err());
    let (stream_win, stream_plan) = plan_streamed_cmi_render(
        max_160m_filtered,
        Some(max_160m_filtered),
        4096,
        5120,
        0,
        4096,
        0,
        5120,
        MAX_OUTPUT_PIXELS * 4,
        4,
        budget,
    )
    .unwrap();
    assert_eq!(stream_win, (0, 4096, 0, 5120));
    assert!(matches!(stream_plan.dqf, DqfMaskPlan::Tiled { .. }));
    assert!(stream_plan.peak_bytes <= MAX_SINGLE_READ_PEAK_BYTES);

    // 3. End-to-end HDF5 verification: build a real chunked GOES HDF5 payload with flagged DQF
    //    cells, render via `render_goes_frame`, and prove that `CompactDqf` (Whole & Tiled) and
    //    streamed multi-tile CMI rendering produce bit-for-bit identical output and valid counts
    //    to standard whole-grid `GridSamples` rendering while excluding flagged DQF cells.
    let ny = 64;
    let nx = 64;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_vals: Vec<i16> = (0..(ny * nx))
        .map(|i| {
            if i % 29 == 0 {
                32767
            } else {
                ((i * 43 + 19) % 1150) as i16
            }
        })
        .collect();
    let dqf_vals: Vec<u8> = (0..(ny * nx))
        .map(|i| match i % 9 {
            0 => 2,
            1 => 255,
            2 => 1,
            _ => 0,
        })
        .collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };
    let h5_with_dqf = build_test_goes_hdf5(
        &x_axis,
        &y_axis,
        &cmi_vals,
        Some(&dqf_vals),
        Some((16, 16)),
        -75.0,
        "x",
    );
    let h5_no_dqf = build_test_goes_hdf5(
        &x_axis,
        &y_axis,
        &cmi_vals,
        None,
        Some((16, 16)),
        -75.0,
        "x",
    );
    let (png_masked, cov_masked, _) =
        render_goes_frame(&h5_with_dqf, bounds, "visible", 4096).unwrap();
    let (png_unmasked, cov_unmasked, _) =
        render_goes_frame(&h5_no_dqf, bounds, "visible", 4096).unwrap();
    assert!(!png_masked.is_empty());
    assert!(cov_masked > 0.1 && cov_masked < cov_unmasked);
    assert_ne!(png_masked, png_unmasked);

    // Compare standard `Sequential`, `CompactDqf` (`Whole` and `Tiled`), and streamed multi-tile
    // CMI rendering directly against the opened `Hdf5File` on both full and cropped windows.
    let file = Hdf5File::from_bytes_with_options(&h5_with_dqf, hdf5_open_options()).unwrap();
    let cmi_ds = file.dataset("CMI").unwrap();
    let dqf_ds = file.dataset("DQF").unwrap();
    let cmi_chunks = cmi_ds.chunks();
    let dqf_chunks = dqf_ds.chunks();
    let cmi_spec = RegionPlanSpec {
        chunks: cmi_chunks.as_deref(),
        chunk_index: dataset_chunk_index_profile(&file, &cmi_ds),
        chunk_filter_scratch: dataset_chunk_filter_scratch(&file, &cmi_ds, 2),
        elem_size: 2,
        is_full_dataset: true,
    };
    let dqf_spec = RegionPlanSpec {
        chunks: dqf_chunks.as_deref(),
        chunk_index: dataset_chunk_index_profile(&file, &dqf_ds),
        chunk_filter_scratch: dataset_chunk_filter_scratch(&file, &dqf_ds, 1),
        elem_size: 1,
        is_full_dataset: true,
    };

    // Force streamed dispatch through the real shared frame renderer (`render_goes_frame_file`)
    // on the 8 KiB CMI + 4 KiB DQF HDF5 fixture using a 10 KiB peak budget that rejects whole-grid
    // `plan_goes_render_window` (~12.3 KiB minimum) while admitting `plan_streamed_cmi_render`,
    // and assert decoded PNG pixels and coverage match `render_goes_frame` bit-for-bit.
    let small_stream_budget = ReadBudget {
        parallel_total_bytes: 0,
        parallel_scratch_bytes: 4 * 1024,
        serial_slice_peak_bytes: 10 * 1024,
        max_peak_bytes: 10 * 1024,
    };
    assert!(plan_goes_render_window(
        cmi_spec,
        Some(dqf_spec),
        false,
        ny,
        nx,
        0,
        ny,
        0,
        nx,
        2,
        small_stream_budget,
    )
    .is_err());
    for channel in ["visible", "infrared"] {
        let (ref_png, ref_cov, _) = render_goes_frame(&h5_with_dqf, bounds, channel, 256).unwrap();
        let (unmasked_png, unmasked_cov, _) =
            render_goes_frame(&h5_no_dqf, bounds, channel, 256).unwrap();
        let (stream_png, stream_cov, _) =
            render_goes_frame_with_budget(&h5_with_dqf, bounds, channel, 256, small_stream_budget)
                .unwrap();
        let (ref_meta, ref_decoded) = decode_test_png(&ref_png);
        let (_, unmasked_decoded) = decode_test_png(&unmasked_png);
        let (stream_meta, stream_decoded) = decode_test_png(&stream_png);
        assert_eq!(stream_meta, ref_meta, "PNG metadata mismatch for {channel}");
        assert_eq!(
            stream_decoded, ref_decoded,
            "streamed frame renderer pixels must match ordinary render_goes_frame for {channel}"
        );
        assert_eq!(stream_cov, ref_cov);
        assert!(stream_cov < unmasked_cov);
        assert_ne!(stream_decoded, unmasked_decoded);
    }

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
    let width = 40;
    let height_px = 40;
    let total_pixels = width * height_px;
    let longitude: Vec<_> = (0..width)
        .map(|col| {
            let lon =
                bounds.west + (bounds.east - bounds.west) * (col as f64) / ((width - 1) as f64);
            let lam = (lon - (-75.0)).to_radians();
            (lam.sin(), lam.cos())
        })
        .collect();
    let (cy0, cy1, cx0, cx1) = needed_source_window(
        bounds, -75.0, width, height_px, ny, nx, &longitude, &x_lookup, &y_lookup, &geom,
    );
    // Force a non-chunk-aligned crop window on our 64x64 fixture (needed_source_window skips
    // <65,536 cells). `40°N` projects to `yi = 7`, so `(8, 56, 8, 56)` must trigger out-of-window
    // `None` while `(4, 60, 4, 60)` covers every projected pixel across partial 16x16 edge chunks.
    let crop_win = if (cy0, cy1, cx0, cx1) == (0, ny, 0, nx) {
        (4, 60, 4, 60)
    } else {
        (cy0, cy1, cx0, cx1)
    };

    let base_sched = plan_cmi_dqf_reads(cmi_spec, Some(dqf_spec), 0, ny, 0, nx, 2, budget).unwrap();
    let (base_cmi, base_dqf, _) = execute_cmi_dqf_reads(
        &cmi_ds,
        Some(&dqf_ds),
        Some(dqf_spec),
        ny,
        nx,
        0,
        ny,
        0,
        nx,
        &base_sched,
    )
    .unwrap();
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
    let base_check = DqfCheck::from_source_with_stride(base_dqf.as_ref(), None, &full_grid);
    let mut ref_pixels = vec![0_u8; total_pixels * 2];
    let ref_valid = render_samples_into::<false>(
        &mut ref_pixels,
        &base_cmi,
        &base_check,
        &full_grid,
        (0, ny, 0, nx),
        true,
        total_pixels,
    )
    .unwrap();
    assert!(ref_valid > 0);

    // CompactDqf with Whole DQF bitmask and Tiled DQF bitmask on the cropped window.
    let (wy0, wy1, wx0, wx1) = crop_win;
    let crop_grid = RenderGrid {
        y_off: wy0,
        x_off: wx0,
        sub_ny: wy1 - wy0,
        sub_nx: wx1 - wx0,
        ..full_grid
    };
    let cmi_crop_plan = plan_region_read(
        RegionPlanSpec {
            is_full_dataset: false,
            ..cmi_spec
        },
        wy0,
        wy1,
        wx0,
        wx1,
        2,
        budget,
    )
    .unwrap();
    let whole_dqf_mask = plan_dqf_bitmask(
        RegionPlanSpec {
            is_full_dataset: false,
            ..dqf_spec
        },
        wy0,
        wy1,
        wx0,
        wx1,
        2,
        budget,
    )
    .unwrap();
    let tiled_dqf_mask = DqfMaskPlan::Tiled {
        step_y: 16,
        step_x: 16,
        tile_budget: budget,
        bitmask_bytes: dqf_bitmask_bytes((wy1 - wy0) * (wx1 - wx0)),
        peak_bytes: 4096,
        retained_after_drop_bytes: 4096,
    };
    for mask_plan in [whole_dqf_mask, tiled_dqf_mask] {
        let compact_sched = PairReadSchedule::CompactDqf {
            cmi: cmi_crop_plan.clone(),
            dqf: mask_plan,
            dqf_window: DqfReadWindow::SameAsCmi,
        };
        let (c_cmi, c_dqf, _) = execute_cmi_dqf_reads(
            &cmi_ds,
            Some(&dqf_ds),
            Some(dqf_spec),
            ny,
            nx,
            wy0,
            wy1,
            wx0,
            wx1,
            &compact_sched,
        )
        .unwrap();
        assert!(matches!(c_dqf, Some(DqfSource::Bitmask(_))));
        let c_check = DqfCheck::from_source_with_stride(c_dqf.as_ref(), None, &crop_grid);
        let mut got_pixels = vec![0_u8; total_pixels * 2];
        let got_valid = render_samples_into::<false>(
            &mut got_pixels,
            &c_cmi,
            &c_check,
            &crop_grid,
            crop_win,
            true,
            total_pixels,
        )
        .unwrap();
        assert_eq!(got_valid, ref_valid);
        assert_eq!(got_pixels, ref_pixels);
    }

    // Streamed multi-tile CMI rendering (16 x 16 tiles across the cropped window) with a
    // full-grid DqfBitmask (`DqfReadWindow::FullGrid`).
    let full_bitmask = read_dqf_bitmask(
        &dqf_ds,
        dqf_spec,
        0,
        ny,
        0,
        nx,
        &DqfMaskPlan::Tiled {
            step_y: 16,
            step_x: 32,
            tile_budget: budget,
            bitmask_bytes: dqf_bitmask_bytes(ny * nx),
            peak_bytes: 4096,
            retained_after_drop_bytes: 4096,
        },
    )
    .unwrap();
    let full_bitmask_src = DqfSource::Bitmask(full_bitmask);
    let stream_check =
        DqfCheck::from_source_with_stride(Some(&full_bitmask_src), Some(nx), &crop_grid);
    let mut streamed_pixels = vec![0_u8; total_pixels * 2];
    let mut streamed_valid = 0;
    let mut tile_count = 0;
    for tile @ (ty0, ty1, tx0, tx1) in
        iter_stream_tiles(wy0, wy1, wx0, wx1, cmi_spec.chunks, 16, 16)
    {
        tile_count += 1;
        let tp = plan_region_read(
            RegionPlanSpec {
                is_full_dataset: false,
                ..cmi_spec
            },
            ty0,
            ty1,
            tx0,
            tx1,
            1,
            budget,
        )
        .unwrap();
        let tile_samples =
            read_grid_samples_with_plan(&cmi_ds, &tp, ty0, ty1, tx0, tx1, None).unwrap();
        streamed_valid += render_samples_into::<true>(
            &mut streamed_pixels,
            &tile_samples,
            &stream_check,
            &crop_grid,
            tile,
            true,
            total_pixels,
        )
        .unwrap();
    }
    assert!(tile_count >= 4);
    assert_eq!(streamed_valid, ref_valid);
    assert_eq!(streamed_pixels, ref_pixels);

    // Out-of-window crop `(8, 56, 8, 56)` (which clips `yi = 7` at `40°N`) returns `None` on
    // streamed tiles too so `render_goes_frame` retries the full `(0, ny, 0, nx)` grid.
    let too_tight_grid = RenderGrid {
        y_off: 8,
        x_off: 8,
        sub_ny: 48,
        sub_nx: 48,
        ..full_grid
    };
    let first_tile = (8, 16, 8, 16);
    let tp_tight = plan_region_read(
        RegionPlanSpec {
            is_full_dataset: false,
            ..cmi_spec
        },
        8,
        16,
        8,
        16,
        1,
        budget,
    )
    .unwrap();
    let tight_samples =
        read_grid_samples_with_plan(&cmi_ds, &tp_tight, 8, 16, 8, 16, None).unwrap();
    let tight_check =
        DqfCheck::from_source_with_stride(Some(&full_bitmask_src), Some(nx), &too_tight_grid);
    let mut scratch_px = vec![0_u8; total_pixels * 2];
    assert!(render_samples_into::<true>(
        &mut scratch_px,
        &tight_samples,
        &tight_check,
        &too_tight_grid,
        first_tile,
        true,
        total_pixels,
    )
    .is_none());
}

#[test]
fn chunk_index_working_sets_and_retained_caches_are_budgeted_and_inspected() {
    // 1. Heavy chunk-index working sets throttle parallel worker fan-out and reject pathological
    //    chunk counts whose index traversal + retained cache exceeds `max_peak_bytes`.
    //    Use 4,096 records so `MAX_FULL_INDEX_WALK_RECORDS` (16,384) permits 4 parallel calls:
    //    with 0 fixed traversal bytes all 4 bands run, whereas a 12 MiB per-traversal working set
    //    throttles 4 workers down to 2 bands under a 28 MiB parallel scratch ceiling.
    let unthrottled_btree = RegionPlanSpec {
        chunks: Some(&[4, 4]),
        chunk_index: ChunkIndexProfile::FullWalk {
            dataset_chunks: 4_096,
            total_records: 4_096,
            call_fixed_bytes: 0,
        },
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 2,
        is_full_dataset: false,
    };
    let heavy_btree = RegionPlanSpec {
        chunk_index: ChunkIndexProfile::FullWalk {
            dataset_chunks: 4_096,
            total_records: 4_096,
            call_fixed_bytes: 12 * 1024 * 1024, // 12 MiB per concurrent traversal
        },
        ..unthrottled_btree
    };
    let tight_scratch = ReadBudget {
        parallel_total_bytes: 128 * 1024 * 1024,
        parallel_scratch_bytes: 28 * 1024 * 1024, // fits 2 traversals (24 MiB), not 4 (48 MiB)
        serial_slice_peak_bytes: MAX_READ_BYTES,
        max_peak_bytes: MAX_SINGLE_READ_PEAK_BYTES,
    };
    let unthrottled = plan_region_read(unthrottled_btree, 0, 64, 0, 64, 4, tight_scratch).unwrap();
    match unthrottled {
        ReadPlan::Bands {
            bands_count,
            peak_bytes,
            ..
        } => {
            assert_eq!(bands_count, 4);
            assert!(peak_bytes <= tight_scratch.parallel_total_bytes);
        }
        other => panic!("expected 4-band parallel plan without traversal charge, got {other:?}"),
    }
    let throttled = plan_region_read(heavy_btree, 0, 64, 0, 64, 4, tight_scratch).unwrap();
    match throttled {
        ReadPlan::Bands {
            bands_count,
            peak_bytes,
            ..
        } => {
            assert_eq!(bands_count, 2);
            assert!(peak_bytes <= tight_scratch.parallel_total_bytes);
        }
        other => panic!("expected 2-band parallel plan under 12 MiB index walk, got {other:?}"),
    }

    // Pathological B-tree chunk count whose per-traversal working set + retained cache exceeds
    // `max_peak_bytes` (8M records -> 256 MiB > 192 MiB) is rejected across RawFull, Serial,
    // Bands, and Tiles before reading.
    let excessive_chunks = RegionPlanSpec {
        chunks: Some(&[1, 1]),
        chunk_index: ChunkIndexProfile::full_walk(8_000_000),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: true,
    };
    assert!(plan_region_read(
        excessive_chunks,
        0,
        2000,
        0,
        4000,
        4,
        ReadBudget::default_goes()
    )
    .is_err());

    // 2. Retained `Dataset::chunk_entry_cache` / `full_chunk_entries` bytes on the first dataset
    //    are charged against the second dataset's admission budget.
    let cmi_many_chunks = RegionPlanSpec {
        chunks: Some(&[16, 16]),
        chunk_index: ChunkIndexProfile::Direct {
            dataset_chunks: 65_536, // ~3 MiB retained in full_chunk_entries / slice cache
            call_fixed_bytes: 0,
            raw_full_extra_bytes: 65_536 * 32,
        },
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 2,
        is_full_dataset: true,
    };
    let cmi_alone = plan_region_read(
        cmi_many_chunks,
        0,
        4096,
        0,
        4096,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    let cmi_dest = 4096 * 4096 * 2;
    assert!(
        cmi_alone.retained_bytes(cmi_dest) > cmi_dest,
        "chunked plan must charge retained HDF5 chunk-entry cache bytes"
    );

    // Tight 128 MiB ceiling on two symmetric 2048 x 2048 f64 single-chunk datasets (32 MiB dest,
    // 96 MiB serial decode peak each): without index accounting (32 MiB retained + 96 MiB peak =
    // 128 MiB) the sequential pair fits, whereas charging the first dataset's retained
    // `Dataset::chunk_entry_cache` allocation pushes `retained + second_peak` past 128 MiB.
    let single_32m_no_idx = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        chunk_index: ChunkIndexProfile::SyntheticNoIndex,
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let single_32m_with_idx = RegionPlanSpec {
        chunk_index: ChunkIndexProfile::direct(),
        ..single_32m_no_idx
    };
    let razor_budget = ReadBudget {
        parallel_total_bytes: 0,
        parallel_scratch_bytes: 0,
        serial_slice_peak_bytes: 128 * 1024 * 1024,
        max_peak_bytes: 128 * 1024 * 1024,
    };
    assert!(plan_cmi_dqf_reads(
        single_32m_no_idx,
        Some(single_32m_no_idx),
        0,
        2048,
        0,
        2048,
        1,
        razor_budget,
    )
    .is_ok());
    assert!(plan_cmi_dqf_reads(
        single_32m_with_idx,
        Some(single_32m_with_idx),
        0,
        2048,
        0,
        2048,
        1,
        razor_budget,
    )
    .is_err());

    // 3. `ChunkIndexProfile::UnboundedLayout` disables multi-worker slice fan-out and concurrent
    //    pair scheduling while still allowing bounded serial reads.
    let unbounded_layout_cmi = RegionPlanSpec {
        chunks: Some(&[64, 64]),
        chunk_index: ChunkIndexProfile::UnboundedLayout {
            dataset_chunks: 256,
        },
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 2,
        is_full_dataset: false,
    };
    let unbounded_single = plan_region_read(
        unbounded_layout_cmi,
        0,
        1024,
        0,
        1024,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(unbounded_single, ReadPlan::Serial { .. }));
    let dqf_contig_small = RegionPlanSpec {
        chunks: None,
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: false,
    };
    let unbounded_pair = plan_cmi_dqf_reads(
        unbounded_layout_cmi,
        Some(dqf_contig_small),
        0,
        1024,
        0,
        1024,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(matches!(
        unbounded_pair,
        PairReadSchedule::Sequential {
            cmi: ReadPlan::Serial { .. },
            ..
        }
    ));

    // 4. Real HDF5 inspection (`dataset_chunk_index_profile`):
    //    - In-memory GOES HDF5 fixture: contiguous `x` and Implicit chunked `CMI` classify as
    //      `ChunkIndexProfile::Direct` with exact `dataset_chunks`.
    //    - Real OPERA HDF5 radar fixtures on disk: chunked B-tree v1 datasets classify as
    //      `ChunkIndexProfile::FullWalk` with non-zero record counts and node traversal budgets.
    let x_axis: Vec<f64> = (0..32).map(|i| -0.1 + 0.005 * (i as f64)).collect();
    let y_axis: Vec<f64> = (0..32).map(|i| 0.1 - 0.005 * (i as f64)).collect();
    let h5_goes = build_test_goes_hdf5(
        &x_axis,
        &y_axis,
        &vec![500_i16; 32 * 32],
        Some(&vec![0_u8; 32 * 32]),
        Some((16, 16)),
        -75.0,
        "x",
    );
    let goes_file = Hdf5File::from_bytes_with_options(&h5_goes, hdf5_open_options()).unwrap();
    let x_ds = goes_file.dataset("x").unwrap();
    let cmi_ds = goes_file.dataset("CMI").unwrap();
    assert_eq!(
        dataset_chunk_index_profile(&goes_file, &x_ds),
        ChunkIndexProfile::direct()
    );
    assert_eq!(
        dataset_chunk_index_profile(&goes_file, &cmi_ds),
        ChunkIndexProfile::Direct {
            dataset_chunks: 4,
            call_fixed_bytes: 0,
            raw_full_extra_bytes: 0,
        }
    );

    let opera_bytes = include_bytes!("../../resources/opera_nohur_20261109_0330.h5");
    let opera_file = Hdf5File::from_bytes_with_options(opera_bytes, hdf5_open_options()).unwrap();
    let opera_ds = opera_file.dataset("dataset1/data1/data").unwrap();
    assert!(opera_ds.chunks().is_some());
    match dataset_chunk_index_profile(&opera_file, &opera_ds) {
        ChunkIndexProfile::FullWalk {
            dataset_chunks,
            total_records,
            call_fixed_bytes,
        } => {
            assert!(dataset_chunks >= 1);
            assert!(total_records >= dataset_chunks);
            assert!(call_fixed_bytes > 0);
        }
        other => panic!("expected FullWalk profile for B-tree v1 HDF5 dataset, got {other:?}"),
    }
}

fn decode_test_png(png_bytes: &[u8]) -> ((u32, u32, png::ColorType, png::BitDepth), Vec<u8>) {
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0_u8; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    (
        (info.width, info.height, info.color_type, info.bit_depth),
        buf,
    )
}

enum TestChunkIndexLayout {
    SingleChunk,
    BTreeV1,
    BTreeV1MultiLeaf,
    BTreeV2,
    FixedArray {
        page_bits: u8,
    },
    FixedArrayWithDeclaredEntries {
        page_bits: u8,
        declared_entries: u64,
    },
}

struct TestChunkedU8Dataset<'a> {
    chunk_dims: (u32, u32),
    filters: &'a [(u16, &'a [u32])],
    /// Stored chunks as `(off_y, off_x, filter_mask, payload)`.
    chunks: Vec<(u64, u64, u32, Vec<u8>)>,
    use_single_chunk_layout: bool,
    index_layout: Option<TestChunkIndexLayout>,
    fill: u8,
    scale: f64,
    offset: f64,
}

enum TestCmiSpec<'a> {
    I16Contiguous {
        values: &'a [i16],
        scale: f64,
        offset: f64,
    },
    I16Implicit {
        values: &'a [i16],
        chunk_dims: (u32, u32),
        scale: f64,
        offset: f64,
    },
    U8Filtered(TestChunkedU8Dataset<'a>),
}

fn pack_u8_btree_chunks<F>(
    values: &[u8],
    ny: usize,
    nx: usize,
    cy: u32,
    cx: u32,
    fill: u8,
    mut transform: F,
) -> Vec<(u64, u64, u32, Vec<u8>)>
where
    F: FnMut(usize, usize, Vec<u8>) -> (u32, Vec<u8>),
{
    let cy_u = cy as usize;
    let cx_u = cx as usize;
    let n_cr = ny.div_ceil(cy_u);
    let n_cc = nx.div_ceil(cx_u);
    let mut out = Vec::with_capacity(n_cr * n_cc);
    for cr in 0..n_cr {
        for cc in 0..n_cc {
            let mut raw = Vec::with_capacity(cy_u * cx_u);
            for lr in 0..cy_u {
                for lc in 0..cx_u {
                    let r = cr * cy_u + lr;
                    let c = cc * cx_u + lc;
                    raw.push(if r < ny && c < nx {
                        values[r * nx + c]
                    } else {
                        fill
                    });
                }
            }
            let (mask, payload) = transform(cr, cc, raw);
            out.push(((cr * cy_u) as u64, (cc * cx_u) as u64, mask, payload));
        }
    }
    out
}

fn build_filtered_goes_hdf5(
    x_axis: &[f64],
    y_axis: &[f64],
    cmi: TestCmiSpec<'_>,
    dqf: Option<TestChunkedU8Dataset<'_>>,
    lon_origin: f64,
) -> Vec<u8> {
    use hdf5_reader::checksum::jenkins_lookup3;
    use hdf5_reader::superblock::HDF5_MAGIC;

    let nx = x_axis.len();
    let ny = y_axis.len();
    let pad8 = |bytes: &[u8]| -> Vec<u8> {
        let mut out = bytes.to_vec();
        out.resize((bytes.len() + 7) & !7, 0);
        out
    };
    let ohdr_msg = |msg_type: u8, payload: &[u8]| -> Vec<u8> {
        let mut m = Vec::with_capacity(4 + payload.len());
        m.push(msg_type);
        m.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        m.push(0);
        m.extend_from_slice(payload);
        m
    };
    let build_ohdr = |msgs: &[Vec<u8>]| -> Vec<u8> {
        let body_len: usize = msgs.iter().map(Vec::len).sum();
        let mut out = Vec::with_capacity(10 + body_len + 4);
        out.extend_from_slice(b"OHDR");
        out.push(2);
        out.push(0x02);
        out.extend_from_slice(&(body_len as u32).to_le_bytes());
        for m in msgs {
            out.extend_from_slice(m);
        }
        let csum = jenkins_lookup3(&out);
        out.extend_from_slice(&csum.to_le_bytes());
        out
    };
    let ds_bytes = |dims: &[u64]| -> Vec<u8> {
        let mut b = vec![1, dims.len() as u8, 0, 0, 0, 0, 0, 0];
        for &d in dims {
            b.extend_from_slice(&d.to_le_bytes());
        }
        b
    };
    let dt_f64 = || -> Vec<u8> {
        let mut b = Vec::with_capacity(20);
        b.extend_from_slice(&(1_u32 | (1 << 4) | (0x20 << 8)).to_le_bytes());
        b.extend_from_slice(&8_u32.to_le_bytes());
        b.extend_from_slice(&0_u16.to_le_bytes());
        b.extend_from_slice(&64_u16.to_le_bytes());
        b.extend_from_slice(&[52, 11, 0, 52]);
        b.extend_from_slice(&1023_u32.to_le_bytes());
        b
    };
    let dt_int = |size: u8, signed: bool| -> Vec<u8> {
        let mut b = Vec::with_capacity(12);
        let flags = if signed { 0x08_u32 } else { 0 };
        b.extend_from_slice(&((1 << 4) | (flags << 8)).to_le_bytes());
        b.extend_from_slice(&(u32::from(size)).to_le_bytes());
        b.extend_from_slice(&0_u16.to_le_bytes());
        b.extend_from_slice(&(u16::from(size) * 8).to_le_bytes());
        b
    };
    let dt_str = |len: usize| -> Vec<u8> {
        let mut b = Vec::with_capacity(8);
        b.extend_from_slice(&(3_u32 | (1 << 4)).to_le_bytes());
        b.extend_from_slice(&(len as u32).to_le_bytes());
        b
    };
    let attr_msg = |name: &str, dt: &[u8], raw_val: &[u8]| -> Vec<u8> {
        let ds = ds_bytes(&[]);
        let mut p = Vec::new();
        p.push(1);
        p.push(0);
        p.extend_from_slice(&(name.len() as u16).to_le_bytes());
        p.extend_from_slice(&(dt.len() as u16).to_le_bytes());
        p.extend_from_slice(&(ds.len() as u16).to_le_bytes());
        p.extend_from_slice(&pad8(name.as_bytes()));
        p.extend_from_slice(&pad8(dt));
        p.extend_from_slice(&pad8(&ds));
        p.extend_from_slice(raw_val);
        ohdr_msg(0x0C, &p)
    };
    let link_msg = |name: &str, addr: u64| -> Vec<u8> {
        let mut p = Vec::with_capacity(3 + name.len() + 8);
        p.push(1);
        p.push(0);
        p.push(name.len() as u8);
        p.extend_from_slice(name.as_bytes());
        p.extend_from_slice(&addr.to_le_bytes());
        ohdr_msg(0x06, &p)
    };
    let layout_contig = |addr: u64, size: usize| -> Vec<u8> {
        let mut p = vec![4, 1];
        p.extend_from_slice(&addr.to_le_bytes());
        p.extend_from_slice(&(size as u64).to_le_bytes());
        ohdr_msg(0x08, &p)
    };
    let layout_implicit_2d = |cy: u32, cx: u32, addr: u64| -> Vec<u8> {
        let mut p = vec![4, 2, 0, 2, 4];
        p.extend_from_slice(&cy.to_le_bytes());
        p.extend_from_slice(&cx.to_le_bytes());
        p.push(2);
        p.extend_from_slice(&addr.to_le_bytes());
        ohdr_msg(0x08, &p)
    };
    let filter_pipeline_msg = |filters: &[(u16, &[u32])]| -> Vec<u8> {
        let mut p = vec![2_u8, filters.len() as u8];
        for &(id, cd) in filters {
            p.extend_from_slice(&id.to_le_bytes());
            if id >= 256 {
                p.extend_from_slice(&0_u16.to_le_bytes());
            }
            p.extend_from_slice(&1_u16.to_le_bytes());
            p.extend_from_slice(&(cd.len() as u16).to_le_bytes());
            for &val in cd {
                p.extend_from_slice(&val.to_le_bytes());
            }
        }
        ohdr_msg(0x0B, &p)
    };

    let mut file = vec![0_u8; 48];
    let push_blob = |buf: &mut Vec<u8>, bytes: &[u8]| -> u64 {
        buf.resize((buf.len() + 7) & !7, 0);
        let addr = buf.len() as u64;
        buf.extend_from_slice(bytes);
        addr
    };
    let emit_u8_chunked_layout = |buf: &mut Vec<u8>, spec: &TestChunkedU8Dataset<'_>| -> Vec<u8> {
        let (cy, cx) = spec.chunk_dims;
        let mode = match &spec.index_layout {
            Some(layout) => layout,
            None if spec.use_single_chunk_layout => &TestChunkIndexLayout::SingleChunk,
            None => &TestChunkIndexLayout::BTreeV1,
        };
        let mut dedup_payloads = HashMap::<Vec<u8>, u64>::new();
        let mut place_dedup = |b: &mut Vec<u8>, payload: &[u8]| -> u64 {
            if let Some(&addr) = dedup_payloads.get(payload) {
                addr
            } else {
                let addr = push_blob(b, payload);
                dedup_payloads.insert(payload.to_vec(), addr);
                addr
            }
        };
        match *mode {
            TestChunkIndexLayout::SingleChunk => {
                assert_eq!(spec.chunks.len(), 1);
                let (_, _, mask, ref payload) = spec.chunks[0];
                let chunk_addr = place_dedup(buf, payload);
                let mut p = vec![4, 2, 0x02, 2, 4];
                p.extend_from_slice(&cy.to_le_bytes());
                p.extend_from_slice(&cx.to_le_bytes());
                p.push(1);
                p.extend_from_slice(&(payload.len() as u64).to_le_bytes());
                p.extend_from_slice(&mask.to_le_bytes());
                p.extend_from_slice(&chunk_addr.to_le_bytes());
                ohdr_msg(0x08, &p)
            }
            TestChunkIndexLayout::BTreeV1 => {
                let mut placed = Vec::with_capacity(spec.chunks.len());
                for (off_y, off_x, mask, payload) in &spec.chunks {
                    let addr = place_dedup(buf, payload);
                    placed.push((*off_y, *off_x, *mask, payload.len() as u32, addr));
                }
                let mut node = Vec::new();
                node.extend_from_slice(b"TREE");
                node.push(1);
                node.push(0);
                node.extend_from_slice(&(placed.len() as u16).to_le_bytes());
                node.extend_from_slice(&u64::MAX.to_le_bytes());
                node.extend_from_slice(&u64::MAX.to_le_bytes());
                for &(off_y, off_x, mask, chunk_size, addr) in &placed {
                    node.extend_from_slice(&chunk_size.to_le_bytes());
                    node.extend_from_slice(&mask.to_le_bytes());
                    node.extend_from_slice(&off_y.to_le_bytes());
                    node.extend_from_slice(&off_x.to_le_bytes());
                    node.extend_from_slice(&0_u64.to_le_bytes());
                    node.extend_from_slice(&addr.to_le_bytes());
                }
                node.extend_from_slice(&0_u32.to_le_bytes());
                node.extend_from_slice(&0_u32.to_le_bytes());
                node.extend_from_slice(&(ny as u64).to_le_bytes());
                node.extend_from_slice(&(nx as u64).to_le_bytes());
                node.extend_from_slice(&0_u64.to_le_bytes());
                let btree_addr = push_blob(buf, &node);
                let mut p = vec![3, 2, 3];
                p.extend_from_slice(&btree_addr.to_le_bytes());
                p.extend_from_slice(&cy.to_le_bytes());
                p.extend_from_slice(&cx.to_le_bytes());
                p.extend_from_slice(&1_u32.to_le_bytes());
                ohdr_msg(0x08, &p)
            }
            TestChunkIndexLayout::BTreeV1MultiLeaf => {
                // One 1-entry leaf node per chunk under a level-1 root node so tests can exceed
                // `MAX_BOUNDED_BTREE_V1_NODES` (512) with tiny in-memory fixtures.
                let mut leaf_entries = Vec::with_capacity(spec.chunks.len());
                for (off_y, off_x, mask, payload) in &spec.chunks {
                    let chunk_addr = place_dedup(buf, payload);
                    let chunk_size = payload.len() as u32;
                    let mut leaf = Vec::with_capacity(96);
                    leaf.extend_from_slice(b"TREE");
                    leaf.push(1);
                    leaf.push(0);
                    leaf.extend_from_slice(&1_u16.to_le_bytes());
                    leaf.extend_from_slice(&u64::MAX.to_le_bytes());
                    leaf.extend_from_slice(&u64::MAX.to_le_bytes());
                    leaf.extend_from_slice(&chunk_size.to_le_bytes());
                    leaf.extend_from_slice(&mask.to_le_bytes());
                    leaf.extend_from_slice(&off_y.to_le_bytes());
                    leaf.extend_from_slice(&off_x.to_le_bytes());
                    leaf.extend_from_slice(&0_u64.to_le_bytes());
                    leaf.extend_from_slice(&chunk_addr.to_le_bytes());
                    leaf.extend_from_slice(&0_u32.to_le_bytes());
                    leaf.extend_from_slice(&0_u32.to_le_bytes());
                    leaf.extend_from_slice(&off_y.to_le_bytes());
                    leaf.extend_from_slice(&(off_x + u64::from(cx)).to_le_bytes());
                    leaf.extend_from_slice(&0_u64.to_le_bytes());
                    let leaf_addr = push_blob(buf, &leaf);
                    leaf_entries.push((*off_y, *off_x, leaf_addr));
                }
                let mut root = Vec::new();
                root.extend_from_slice(b"TREE");
                root.push(1);
                root.push(1);
                root.extend_from_slice(&(leaf_entries.len() as u16).to_le_bytes());
                root.extend_from_slice(&u64::MAX.to_le_bytes());
                root.extend_from_slice(&u64::MAX.to_le_bytes());
                for &(off_y, off_x, leaf_addr) in &leaf_entries {
                    root.extend_from_slice(&0_u32.to_le_bytes());
                    root.extend_from_slice(&0_u32.to_le_bytes());
                    root.extend_from_slice(&off_y.to_le_bytes());
                    root.extend_from_slice(&off_x.to_le_bytes());
                    root.extend_from_slice(&0_u64.to_le_bytes());
                    root.extend_from_slice(&leaf_addr.to_le_bytes());
                }
                root.extend_from_slice(&0_u32.to_le_bytes());
                root.extend_from_slice(&0_u32.to_le_bytes());
                root.extend_from_slice(&(ny as u64).to_le_bytes());
                root.extend_from_slice(&(nx as u64).to_le_bytes());
                root.extend_from_slice(&0_u64.to_le_bytes());
                let root_addr = push_blob(buf, &root);
                let mut p = vec![3, 2, 3];
                p.extend_from_slice(&root_addr.to_le_bytes());
                p.extend_from_slice(&cy.to_le_bytes());
                p.extend_from_slice(&cx.to_le_bytes());
                p.extend_from_slice(&1_u32.to_le_bytes());
                ohdr_msg(0x08, &p)
            }
            TestChunkIndexLayout::FixedArray { page_bits }
            | TestChunkIndexLayout::FixedArrayWithDeclaredEntries { page_bits, .. } => {
                let declared_override = match *mode {
                    TestChunkIndexLayout::FixedArrayWithDeclaredEntries {
                        declared_entries,
                        ..
                    } => Some(declared_entries),
                    _ => None,
                };
                let n_cr = ny.div_ceil(cy as usize);
                let n_cc = nx.div_ceil(cx as usize);
                let num_entries = n_cr * n_cc;
                let header_entries = declared_override.unwrap_or(num_entries as u64);
                let is_filtered = !spec.filters.is_empty();
                let entry_size: u8 = if is_filtered { 16 } else { 8 };
                let client_id: u8 = u8::from(is_filtered);
                let mut slots = vec![(u64::MAX, 0_u32, 0_u32); num_entries];
                for (off_y, off_x, mask, payload) in &spec.chunks {
                    let cr = (*off_y as usize) / (cy as usize);
                    let cc = (*off_x as usize) / (cx as usize);
                    let addr = place_dedup(buf, payload);
                    slots[cr * n_cc + cc] = (addr, payload.len() as u32, *mask);
                }
                if let Some(decl) =
                    declared_override.filter(|&d| d <= 16 && (d as usize) > num_entries)
                {
                    slots.resize(decl as usize, (u64::MAX, 0_u32, 0_u32));
                }
                // Reserve aligned `FAHD` (28 B) first so `FADB` can reference `fahd_addr`.
                let fahd_addr = push_blob(buf, &[0_u8; 28]);
                let per_page = (page_bits > 0)
                    .then(|| 1_usize << u32::from(page_bits))
                    .filter(|&pp| slots.len() > pp);
                let mut fadb = Vec::new();
                fadb.extend_from_slice(b"FADB");
                fadb.push(0);
                fadb.push(client_id);
                fadb.extend_from_slice(&fahd_addr.to_le_bytes());
                let push_entry = |dst: &mut Vec<u8>, &(addr, sz, mask): &(u64, u32, u32)| {
                    dst.extend_from_slice(&addr.to_le_bytes());
                    if is_filtered {
                        dst.extend_from_slice(&sz.to_le_bytes());
                        dst.extend_from_slice(&mask.to_le_bytes());
                    }
                };
                if let Some(pp) = per_page {
                    let num_pages = slots.len().div_ceil(pp);
                    let bitmap_bytes = num_pages.div_ceil(8);
                    fadb.extend_from_slice(&vec![0xFF_u8; bitmap_bytes]);
                    let hdr_csum = jenkins_lookup3(&fadb);
                    fadb.extend_from_slice(&hdr_csum.to_le_bytes());
                    for page_entries in slots.chunks(pp) {
                        let page_start = fadb.len();
                        for entry in page_entries {
                            push_entry(&mut fadb, entry);
                        }
                        let page_csum = jenkins_lookup3(&fadb[page_start..]);
                        fadb.extend_from_slice(&page_csum.to_le_bytes());
                    }
                } else {
                    for entry in &slots {
                        push_entry(&mut fadb, entry);
                    }
                    let csum = jenkins_lookup3(&fadb);
                    fadb.extend_from_slice(&csum.to_le_bytes());
                }
                let fadb_addr = push_blob(buf, &fadb);
                let mut fahd = Vec::with_capacity(28);
                fahd.extend_from_slice(b"FAHD");
                fahd.push(0);
                fahd.push(client_id);
                fahd.push(entry_size);
                fahd.push(page_bits);
                fahd.extend_from_slice(&header_entries.to_le_bytes());
                fahd.extend_from_slice(&fadb_addr.to_le_bytes());
                let fahd_csum = jenkins_lookup3(&fahd);
                fahd.extend_from_slice(&fahd_csum.to_le_bytes());
                let fahd_off = fahd_addr as usize;
                buf[fahd_off..fahd_off + 28].copy_from_slice(&fahd);

                let mut p = vec![4, 2, 0, 2, 4];
                p.extend_from_slice(&cy.to_le_bytes());
                p.extend_from_slice(&cx.to_le_bytes());
                p.push(3);
                p.push(page_bits);
                p.extend_from_slice(&fahd_addr.to_le_bytes());
                ohdr_msg(0x08, &p)
            }
            TestChunkIndexLayout::BTreeV2 => {
                let is_filtered = !spec.filters.is_empty();
                let btree_type: u8 = if is_filtered { 11 } else { 10 };
                let record_size: usize = if is_filtered { 32 } else { 24 };
                let node_size: usize = 512;
                let mut placed = Vec::with_capacity(spec.chunks.len());
                for (off_y, off_x, mask, payload) in &spec.chunks {
                    let addr = place_dedup(buf, payload);
                    placed.push((
                        *off_y / u64::from(cy),
                        *off_x / u64::from(cx),
                        *mask,
                        payload.len() as u32,
                        addr,
                    ));
                }
                placed.sort_by_key(|&(sy, sx, _, _, _)| (sy, sx));
                assert!(placed.len() >= 3 && placed.len() <= 31);
                let push_v2_rec =
                    |dst: &mut Vec<u8>, &(sy, sx, mask, sz, addr): &(u64, u64, u32, u32, u64)| {
                        dst.extend_from_slice(&addr.to_le_bytes());
                        if is_filtered {
                            dst.extend_from_slice(&sz.to_le_bytes());
                            dst.extend_from_slice(&mask.to_le_bytes());
                        }
                        dst.extend_from_slice(&sy.to_le_bytes());
                        dst.extend_from_slice(&sx.to_le_bytes());
                    };
                let build_btlf = |recs: &[(u64, u64, u32, u32, u64)]| -> Vec<u8> {
                    let mut node = Vec::with_capacity(node_size);
                    node.extend_from_slice(b"BTLF");
                    node.push(0);
                    node.push(btree_type);
                    for r in recs {
                        push_v2_rec(&mut node, r);
                    }
                    let csum = jenkins_lookup3(&node);
                    node.extend_from_slice(&csum.to_le_bytes());
                    node.resize(node_size, 0);
                    node
                };
                let mid = placed.len() / 2;
                let leaf0_recs = &placed[..mid];
                let sep_rec = &placed[mid];
                let leaf1_recs = &placed[mid + 1..];
                let leaf0_addr = push_blob(buf, &build_btlf(leaf0_recs));
                let leaf1_addr = push_blob(buf, &build_btlf(leaf1_recs));

                let mut root = Vec::with_capacity(node_size);
                root.extend_from_slice(b"BTIN");
                root.push(0);
                root.push(btree_type);
                push_v2_rec(&mut root, sep_rec);
                root.extend_from_slice(&leaf0_addr.to_le_bytes());
                root.push(leaf0_recs.len() as u8);
                root.extend_from_slice(&leaf1_addr.to_le_bytes());
                root.push(leaf1_recs.len() as u8);
                let root_csum = jenkins_lookup3(&root);
                root.extend_from_slice(&root_csum.to_le_bytes());
                root.resize(node_size, 0);
                let root_addr = push_blob(buf, &root);

                let mut bthd = Vec::with_capacity(38);
                bthd.extend_from_slice(b"BTHD");
                bthd.push(0);
                bthd.push(btree_type);
                bthd.extend_from_slice(&(node_size as u32).to_le_bytes());
                bthd.extend_from_slice(&(record_size as u16).to_le_bytes());
                bthd.extend_from_slice(&1_u16.to_le_bytes());
                bthd.push(100);
                bthd.push(40);
                bthd.extend_from_slice(&root_addr.to_le_bytes());
                bthd.extend_from_slice(&1_u16.to_le_bytes());
                bthd.extend_from_slice(&(placed.len() as u64).to_le_bytes());
                let bthd_csum = jenkins_lookup3(&bthd);
                bthd.extend_from_slice(&bthd_csum.to_le_bytes());
                let bthd_addr = push_blob(buf, &bthd);

                let mut p = vec![4, 2, 0, 2, 4];
                p.extend_from_slice(&cy.to_le_bytes());
                p.extend_from_slice(&cx.to_le_bytes());
                p.push(5);
                p.extend_from_slice(&[0_u8; 6]);
                p.extend_from_slice(&bthd_addr.to_le_bytes());
                ohdr_msg(0x08, &p)
            }
        }
    };

    let x_raw: Vec<u8> = x_axis.iter().flat_map(|v| v.to_le_bytes()).collect();
    let y_raw: Vec<u8> = y_axis.iter().flat_map(|v| v.to_le_bytes()).collect();
    let x_data_addr = push_blob(&mut file, &x_raw);
    let y_data_addr = push_blob(&mut file, &y_raw);
    let proj_data_addr = push_blob(&mut file, &0_i32.to_le_bytes());

    let f64_dt = dt_f64();
    let i16_dt = dt_int(2, true);
    let u8_dt = dt_int(1, false);

    let x_ohdr = build_ohdr(&[
        ohdr_msg(0x01, &ds_bytes(&[nx as u64])),
        ohdr_msg(0x03, &f64_dt),
        layout_contig(x_data_addr, x_raw.len()),
    ]);
    let x_addr = push_blob(&mut file, &x_ohdr);

    let y_ohdr = build_ohdr(&[
        ohdr_msg(0x01, &ds_bytes(&[ny as u64])),
        ohdr_msg(0x03, &f64_dt),
        layout_contig(y_data_addr, y_raw.len()),
    ]);
    let y_addr = push_blob(&mut file, &y_ohdr);

    let proj_ohdr = build_ohdr(&[
        ohdr_msg(0x01, &ds_bytes(&[])),
        ohdr_msg(0x03, &dt_int(4, true)),
        layout_contig(proj_data_addr, 4),
        attr_msg(
            "perspective_point_height",
            &f64_dt,
            &35_786_023.0_f64.to_le_bytes(),
        ),
        attr_msg(
            "longitude_of_projection_origin",
            &f64_dt,
            &lon_origin.to_le_bytes(),
        ),
        attr_msg("sweep_angle_axis", &dt_str(1), b"x"),
        attr_msg("semi_major_axis", &f64_dt, &6_378_137.0_f64.to_le_bytes()),
        attr_msg(
            "semi_minor_axis",
            &f64_dt,
            &6_356_752.314_14_f64.to_le_bytes(),
        ),
    ]);
    let proj_addr = push_blob(&mut file, &proj_ohdr);

    let cmi_ohdr = match &cmi {
        TestCmiSpec::I16Contiguous {
            values,
            scale,
            offset,
        } => {
            assert_eq!(values.len(), ny * nx);
            let cmi_bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
            let cmi_data_addr = push_blob(&mut file, &cmi_bytes);
            build_ohdr(&[
                ohdr_msg(0x01, &ds_bytes(&[ny as u64, nx as u64])),
                ohdr_msg(0x03, &i16_dt),
                layout_contig(cmi_data_addr, cmi_bytes.len()),
                attr_msg("_FillValue", &i16_dt, &32767_i16.to_le_bytes()),
                attr_msg("scale_factor", &f64_dt, &scale.to_le_bytes()),
                attr_msg("add_offset", &f64_dt, &offset.to_le_bytes()),
            ])
        }
        TestCmiSpec::I16Implicit {
            values,
            chunk_dims: (cy, cx),
            scale,
            offset,
        } => {
            assert_eq!(values.len(), ny * nx);
            let cy_u = *cy as usize;
            let cx_u = *cx as usize;
            let n_cr = ny.div_ceil(cy_u);
            let n_cc = nx.div_ceil(cx_u);
            let mut cmi_bytes = Vec::with_capacity(n_cr * n_cc * cy_u * cx_u * 2);
            for cr in 0..n_cr {
                for cc in 0..n_cc {
                    for lr in 0..cy_u {
                        for lc in 0..cx_u {
                            let r = cr * cy_u + lr;
                            let c = cc * cx_u + lc;
                            let v = if r < ny && c < nx {
                                values[r * nx + c]
                            } else {
                                32767
                            };
                            cmi_bytes.extend_from_slice(&v.to_le_bytes());
                        }
                    }
                }
            }
            let cmi_data_addr = push_blob(&mut file, &cmi_bytes);
            build_ohdr(&[
                ohdr_msg(0x01, &ds_bytes(&[ny as u64, nx as u64])),
                ohdr_msg(0x03, &i16_dt),
                layout_implicit_2d(*cy, *cx, cmi_data_addr),
                attr_msg("_FillValue", &i16_dt, &32767_i16.to_le_bytes()),
                attr_msg("scale_factor", &f64_dt, &scale.to_le_bytes()),
                attr_msg("add_offset", &f64_dt, &offset.to_le_bytes()),
            ])
        }
        TestCmiSpec::U8Filtered(spec) => {
            let layout_msg = emit_u8_chunked_layout(&mut file, spec);
            let mut msgs = vec![
                ohdr_msg(0x01, &ds_bytes(&[ny as u64, nx as u64])),
                ohdr_msg(0x03, &u8_dt),
                layout_msg,
            ];
            if !spec.filters.is_empty() {
                msgs.push(filter_pipeline_msg(spec.filters));
            }
            msgs.push(attr_msg("_FillValue", &u8_dt, &[spec.fill]));
            msgs.push(attr_msg("scale_factor", &f64_dt, &spec.scale.to_le_bytes()));
            msgs.push(attr_msg("add_offset", &f64_dt, &spec.offset.to_le_bytes()));
            build_ohdr(&msgs)
        }
    };
    let cmi_addr = push_blob(&mut file, &cmi_ohdr);

    let mut root_links = vec![
        link_msg("x", x_addr),
        link_msg("y", y_addr),
        link_msg("goes_imager_projection", proj_addr),
        link_msg("CMI", cmi_addr),
    ];

    if let Some(ref dqf_spec) = dqf {
        let layout_msg = emit_u8_chunked_layout(&mut file, dqf_spec);
        let mut msgs = vec![
            ohdr_msg(0x01, &ds_bytes(&[ny as u64, nx as u64])),
            ohdr_msg(0x03, &u8_dt),
            layout_msg,
        ];
        if !dqf_spec.filters.is_empty() {
            msgs.push(filter_pipeline_msg(dqf_spec.filters));
        }
        msgs.push(attr_msg("_FillValue", &u8_dt, &[dqf_spec.fill]));
        let dqf_ohdr = build_ohdr(&msgs);
        let dqf_addr = push_blob(&mut file, &dqf_ohdr);
        root_links.push(link_msg("DQF", dqf_addr));
    }

    let root_ohdr = build_ohdr(&root_links);
    let root_addr = push_blob(&mut file, &root_ohdr);

    let total_len = file.len() as u64;
    let mut sb = Vec::with_capacity(48);
    sb.extend_from_slice(&HDF5_MAGIC);
    sb.extend_from_slice(&[2, 8, 8, 0]);
    sb.extend_from_slice(&0_u64.to_le_bytes());
    sb.extend_from_slice(&u64::MAX.to_le_bytes());
    sb.extend_from_slice(&total_len.to_le_bytes());
    sb.extend_from_slice(&root_addr.to_le_bytes());
    let sb_csum = jenkins_lookup3(&sb);
    sb.extend_from_slice(&sb_csum.to_le_bytes());
    file[..48].copy_from_slice(&sb);
    file
}

#[test]
fn unsupported_dqf_filter_omits_dqf_and_renders_cmi_cleanly() {
    let ny = 64;
    let nx = 64;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_vals: Vec<i16> = (0..(ny * nx))
        .map(|i| ((i * 37 + 11) % 1100) as i16)
        .collect();
    let dqf_vals: Vec<u8> = (0..(ny * nx))
        .map(|i| if i % 4 == 0 { 2 } else { 0 })
        .collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };

    // Baseline without DQF and baseline with a bounded readable DQF.
    let h5_no_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        None,
        -75.0,
    );
    let h5_valid_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: &[],
            chunks: pack_u8_btree_chunks(&dqf_vals, ny, nx, 16, 16, 255, |_, _, raw| (0, raw)),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );

    // Shape-matched 64x64 DQF declaring an active unsupported user-defined filter (id = 32000,
    // `filter_mask = 0`) with garbage filtered chunk bytes that would fail if DQF were read.
    let unsupported_filters: &[(u16, &[u32])] = &[(32_000, &[])];
    let h5_bad_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: unsupported_filters,
            chunks: pack_u8_btree_chunks(&dqf_vals, ny, nx, 16, 16, 255, |_, _, _| {
                (0, vec![0xde, 0xad, 0xbe, 0xef])
            }),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );

    let parsed = Hdf5File::from_bytes_with_options(&h5_bad_dqf, hdf5_open_options()).unwrap();
    let bad_dqf_ds = parsed.dataset("DQF").unwrap();
    assert_eq!(
        dataset_region_chunk_filter_scratch(&parsed, &bad_dqf_ds, 1, 0, ny, 0, nx),
        ChunkFilterScratch::Unbounded
    );

    let (png_no_dqf, cov_no_dqf, _) =
        render_goes_frame(&h5_no_dqf, bounds, "visible", 4096).unwrap();
    let (_, cov_valid_dqf, _) = render_goes_frame(&h5_valid_dqf, bounds, "visible", 4096).unwrap();
    assert!(cov_valid_dqf < cov_no_dqf);

    let (png_borrowed, cov_borrowed, _) =
        render_goes_frame(&h5_bad_dqf, bounds, "visible", 4096).unwrap();
    let (png_owned, cov_owned, _) =
        render_goes_frame_owned(h5_bad_dqf, bounds, "visible", 4096).unwrap();
    assert_eq!(cov_borrowed, cov_no_dqf);
    assert_eq!(cov_owned, cov_no_dqf);
    assert_eq!(decode_test_png(&png_borrowed), decode_test_png(&png_no_dqf));
    assert_eq!(decode_test_png(&png_owned), decode_test_png(&png_no_dqf));
}

#[test]
fn skipped_filter_mask_chunks_render_cleanly_while_active_unknown_filter_rejects() {
    use std::io::Write;

    let ny = 64;
    let nx = 64;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_u8: Vec<u8> = (0..(ny * nx))
        .map(|i| {
            if i % 31 == 0 {
                255
            } else {
                ((i * 19 + 7) % 240) as u8
            }
        })
        .collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };

    // Unfiltered u8 CMI reference.
    let h5_ref = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: &[],
            chunks: pack_u8_btree_chunks(&cmi_u8, ny, nx, 16, 16, 255, |_, _, raw| (0, raw)),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        None,
        -75.0,
    );
    let (ref_vis_png, ref_vis_cov, _) =
        render_goes_frame(&h5_ref, bounds, "visible", 4096).unwrap();
    let (ref_ir_png, ref_ir_cov, _) = render_goes_frame(&h5_ref, bounds, "infrared", 4096).unwrap();

    // 1. B-tree v1 u8 CMI declaring unsupported filter ID 32000 where every stored chunk skips
    //    bit 0 (`filter_mask = 0b01`): both `render_goes_frame` and `render_goes_frame_owned`
    //    succeed and match the unfiltered reference bit-for-bit.
    let unknown_only: &[(u16, &[u32])] = &[(32_000, &[])];
    let h5_skipped_btree = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: unknown_only,
            chunks: pack_u8_btree_chunks(&cmi_u8, ny, nx, 16, 16, 255, |_, _, raw| (0b01, raw)),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        None,
        -75.0,
    );
    let file_skipped =
        Hdf5File::from_bytes_with_options(&h5_skipped_btree, hdf5_open_options()).unwrap();
    let ds_skipped = file_skipped.dataset("CMI").unwrap();
    assert_eq!(
        dataset_region_chunk_filter_scratch(&file_skipped, &ds_skipped, 1, 0, ny, 0, nx),
        ChunkFilterScratch::SingleBuffer
    );
    let (got_vis_png, got_vis_cov, _) =
        render_goes_frame(&h5_skipped_btree, bounds, "visible", 4096).unwrap();
    let (got_owned_ir_png, got_owned_ir_cov, _) =
        render_goes_frame_owned(h5_skipped_btree, bounds, "infrared", 4096).unwrap();
    assert_eq!(got_vis_cov, ref_vis_cov);
    assert_eq!(got_owned_ir_cov, ref_ir_cov);
    assert_eq!(decode_test_png(&got_vis_png), decode_test_png(&ref_vis_png));
    assert_eq!(
        decode_test_png(&got_owned_ir_png),
        decode_test_png(&ref_ir_png)
    );

    // 2. SingleChunk v4 layout + two-stage pipeline `[Filter(32000), DEFLATE]` where stage 0 is
    //    skipped (`filter_mask = 0b01`) and stage 1 (DEFLATE) is active on the stored chunk.
    let unknown_plus_deflate: &[(u16, &[u32])] = &[
        (32_000, &[]),
        (hdf5_reader::messages::filter_pipeline::FILTER_DEFLATE, &[6]),
    ];
    let deflate_bytes = |raw: &[u8]| -> Vec<u8> {
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(raw).unwrap();
        enc.finish().unwrap()
    };
    let h5_single_chunk_skipped = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (64, 64),
            filters: unknown_plus_deflate,
            chunks: vec![(0, 0, 0b01, deflate_bytes(&cmi_u8))],
            use_single_chunk_layout: true,
            index_layout: None,
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        None,
        -75.0,
    );
    let (sc_borrowed_png, sc_borrowed_cov, _) =
        render_goes_frame(&h5_single_chunk_skipped, bounds, "visible", 4096).unwrap();
    let (sc_owned_png, sc_owned_cov, _) =
        render_goes_frame_owned(h5_single_chunk_skipped, bounds, "visible", 4096).unwrap();
    assert_eq!(sc_borrowed_cov, ref_vis_cov);
    assert_eq!(sc_owned_cov, ref_vis_cov);
    assert_eq!(
        decode_test_png(&sc_borrowed_png),
        decode_test_png(&ref_vis_png)
    );
    assert_eq!(
        decode_test_png(&sc_owned_png),
        decode_test_png(&ref_vis_png)
    );

    // 3. Region-scoped inspection: when chunks in `[0, 32) x [0, 32)` skip `Filter(32000)` while
    //    the bottom-right chunk `(48, 48)` leaves `Filter(32000)` active (`filter_mask = 0`),
    //    `dataset_region_chunk_filter_scratch` admits `[0, 32) x [0, 32)` and rejects the full
    //    grid `[0, 64) x [0, 64)`, and full-grid rendering rejects cleanly.
    let h5_partial_active = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: unknown_only,
            chunks: pack_u8_btree_chunks(&cmi_u8, ny, nx, 16, 16, 255, |cr, cc, raw| {
                let mask = if cr == 3 && cc == 3 { 0 } else { 0b01 };
                (mask, raw)
            }),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        None,
        -75.0,
    );
    let file_partial =
        Hdf5File::from_bytes_with_options(&h5_partial_active, hdf5_open_options()).unwrap();
    let ds_partial = file_partial.dataset("CMI").unwrap();
    assert_eq!(
        dataset_region_chunk_filter_scratch(&file_partial, &ds_partial, 1, 0, 32, 0, 32),
        ChunkFilterScratch::SingleBuffer
    );
    assert_eq!(
        dataset_region_chunk_filter_scratch(&file_partial, &ds_partial, 1, 0, ny, 0, nx),
        ChunkFilterScratch::Unbounded
    );
    assert!(render_goes_frame(&h5_partial_active, bounds, "visible", 4096).is_err());
    assert!(render_goes_frame_owned(h5_partial_active, bounds, "visible", 4096).is_err());
}

#[test]
fn cold_raw_full_peak_counts_both_working_and_cached_chunk_indexes() {
    // 30 MiB full dataset (`3840 x 4096` u16 = 31,457,280 B <= 32 MiB hot full-dataset cache cap)
    // with `32 x 32` chunks (`120 x 128 = 15,360` chunks) on a legacy B-tree (`FullWalk(15,360)`).
    // During cold `read_raw_bytes()`, `hdf5-reader` clones `dst` into `full_dataset_bytes` while
    // BOTH the working `entries: Vec<ChunkEntry>` (`15,360 * 64` B) and cached
    // `full_chunk_entries` (`15,360 * 64 + 128` B) are live alongside the two 30 MiB grid buffers,
    // then drops the working index when `read_raw_bytes()` returns.
    let ny = 3840_usize;
    let nx = 4096_usize;
    let elem_size = 2_usize;
    let total_bytes = ny * nx * elem_size; // 30 MiB
    assert_eq!(total_bytes, 30 * 1024 * 1024);
    let num_chunks = (ny / 32) * (nx / 32);
    assert_eq!(num_chunks, 15_360);

    let spec = RegionPlanSpec {
        chunks: Some(&[32, 32]),
        chunk_index: ChunkIndexProfile::full_walk(num_chunks),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size,
        is_full_dataset: true,
    };

    let working_index_bytes = num_chunks * 64;
    let cached_index_bytes = num_chunks * 64 + 128;
    let expected_retained = 2 * total_bytes + cached_index_bytes;
    let expected_clone_peak = expected_retained + working_index_bytes;

    // Force single-worker branch 3b (`RawFull` <= 32 MiB): `serial_slice_peak_bytes = 60 MiB`
    // excludes whole-window `Serial` (> 63 MiB), and `FullWalk(15,360)` limits slice calls to 1 so
    // multi-call `Bands` / `Tiles` cannot split the B-tree.
    let admit_budget = ReadBudget {
        parallel_total_bytes: 0,
        parallel_scratch_bytes: 0,
        serial_slice_peak_bytes: 60 * 1024 * 1024,
        max_peak_bytes: expected_clone_peak,
    };
    let plan = plan_region_read(spec, 0, ny, 0, nx, 1, admit_budget).unwrap();
    match plan {
        ReadPlan::RawFull {
            peak_bytes,
            retained_bytes,
            ..
        } => {
            assert_eq!(retained_bytes, expected_retained);
            assert_eq!(peak_bytes, expected_clone_peak);
            assert_eq!(plan.retained_bytes(total_bytes), expected_retained);
        }
        other => panic!("expected cold RawFull plan at exact clone peak, got {other:?}"),
    }

    // A budget covering `retained_bytes` (one index copy + 2 grids) without the live working index
    // copy (`expected_clone_peak - 1`) must reject cold `RawFull`.
    let under_clone_peak_budget = ReadBudget {
        max_peak_bytes: expected_clone_peak - 1,
        ..admit_budget
    };
    assert!(plan_region_read(spec, 0, ny, 0, nx, 1, under_clone_peak_budget).is_err());
}

#[test]
fn cumulative_btree_index_walk_limit_blocks_oversized_multi_tile_streams() {
    let budget = ReadBudget::default_goes();

    // 1. 4096 x 5120 f64 (160 MiB) with 4 x 5 chunks = 1,048,576 chunks:
    //    Whether classified as `UnboundedLayout` (> 512 B-tree v1 nodes) or `FullWalk(1,048,576)`,
    //    multi-tile splitting in `plan_dqf_bitmask`, `plan_cmi_dqf_for_window`, and
    //    `plan_streamed_cmi_render` must be refused so the 1M-entry v1 index is never walked
    //    11+ times across tiles.
    for btree_1m in [
        ChunkIndexProfile::UnboundedLayout {
            dataset_chunks: 1_048_576,
        },
        ChunkIndexProfile::full_walk(1_048_576),
    ] {
        let spec_1m = RegionPlanSpec {
            chunks: Some(&[4, 5]),
            chunk_index: btree_1m,
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 8,
            is_full_dataset: true,
        };
        assert!(plan_dqf_bitmask(spec_1m, 0, 4096, 0, 5120, 4, budget).is_err());
        assert!(plan_cmi_dqf_for_window(
            spec_1m,
            Some(spec_1m),
            4096,
            5120,
            0,
            4096,
            0,
            5120,
            4,
            budget
        )
        .is_err());
        assert!(plan_streamed_cmi_render(
            spec_1m,
            Some(spec_1m),
            4096,
            5120,
            0,
            4096,
            0,
            5120,
            MAX_OUTPUT_PIXELS * 4,
            4,
            budget,
        )
        .is_err());
    }

    // 2. Cumulative frame-level enforcement across tiles where each individual tile walk (`2,048`
    //    records <= `MAX_FULL_INDEX_WALK_RECORDS = 16,384`) would pass an isolated per-tile check,
    //    yet an 11-tile streamed sequence (`11 * 2,048 = 22,528 > 16,384`) exceeds the dataset's
    //    cumulative walk allowance on both the outer CMI tile loop and the outer DQF tile loop!
    let btree_160m_2k = RegionPlanSpec {
        chunks: Some(&[64, 160]),
        chunk_index: ChunkIndexProfile::full_walk(2_048),
        chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(64 * 160 * 8 * 2),
        elem_size: 8,
        is_full_dataset: false,
    };
    let direct_160m = RegionPlanSpec {
        chunks: Some(&[2048, 2048]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(64 * 1024 * 1024),
        elem_size: 8,
        is_full_dataset: true,
    };
    // Single tile on `btree_160m_2k` fits easily (1 * 2,048 <= 16,384), while 11 streamed tiles
    // across a 4096 x 5120 crop of a 4200 x 5120 dataset walk 11 * 2,048 = 22,528 > 16,384 records
    // and must be rejected in both `plan_dqf_bitmask` (outer DQF tile loop) and
    // `plan_streamed_cmi_render` (outer CMI and outer DQF tile loops).
    assert!(plan_region_read(btree_160m_2k, 0, 384, 0, 5120, 1, budget).is_ok());
    assert!(plan_dqf_bitmask(btree_160m_2k, 0, 4096, 0, 5120, 4, budget).is_err());
    assert!(plan_streamed_cmi_render(
        btree_160m_2k,
        Some(direct_160m),
        4200,
        5120,
        0,
        4096,
        0,
        5120,
        MAX_OUTPUT_PIXELS * 4,
        4,
        budget,
    )
    .is_err());
    assert!(plan_streamed_cmi_render(
        direct_160m,
        Some(btree_160m_2k),
        4200,
        5120,
        0,
        4096,
        0,
        5120,
        MAX_OUTPUT_PIXELS * 4,
        4,
        budget,
    )
    .is_err());

    // Small v1 B-tree index (`4 x 2 = 8` chunks of `1024 x 2560`, 8 tiles * 8 records = 64 <=
    // 16,384, or 8 tiles * 1,500 records = 12,000 <= 16,384) preserves multi-tile streamed plans.
    let small_btree_ok_spec = RegionPlanSpec {
        chunks: Some(&[1024, 2560]),
        chunk_index: ChunkIndexProfile::full_walk(1_500),
        chunk_filter_scratch: ChunkFilterScratch::BoundedBytes(40 * 1024 * 1024),
        elem_size: 8,
        is_full_dataset: true,
    };
    let (_, small_btree_ok) = plan_streamed_cmi_render(
        small_btree_ok_spec,
        Some(small_btree_ok_spec),
        4096,
        5120,
        0,
        4096,
        0,
        5120,
        MAX_OUTPUT_PIXELS * 4,
        4,
        budget,
    )
    .unwrap();
    assert!(small_btree_ok.peak_bytes <= MAX_SINGLE_READ_PEAK_BYTES);
}

#[test]
fn streamed_tile_dest_rects_skip_empty_tiles_and_match_reference_render() {
    let ny = 64_usize;
    let nx = 64_usize;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_vals: Vec<i16> = (0..(ny * nx))
        .map(|i| {
            if i % 23 == 0 {
                32767
            } else {
                ((i * 53 + 17) % 1180) as i16
            }
        })
        .collect();
    let dqf_vals: Vec<u8> = (0..(ny * nx))
        .map(|i| match i % 7 {
            0 => 2,
            1 => 255,
            2 => 1,
            _ => 0,
        })
        .collect();
    // Sub-sector bounds mapping into a strict subset of the 16 (4x4) 16x16 tiles on the full grid.
    let sub_bounds = Bounds {
        west: -77.0,
        east: -73.0,
        south: 31.0,
        north: 38.0,
    };
    let h5 = build_test_goes_hdf5(
        &x_axis,
        &y_axis,
        &cmi_vals,
        Some(&dqf_vals),
        Some((16, 16)),
        -75.0,
        "x",
    );
    let file = Hdf5File::from_bytes_with_options(&h5, hdf5_open_options()).unwrap();
    let cmi_ds = file.dataset("CMI").unwrap();
    let dqf_ds = file.dataset("DQF").unwrap();
    let cmi_chunks = cmi_ds.chunks();
    let dqf_chunks = dqf_ds.chunks();
    let budget = ReadBudget::default_goes();
    let cmi_spec = RegionPlanSpec {
        chunks: cmi_chunks.as_deref(),
        chunk_index: dataset_chunk_index_profile(&file, &cmi_ds),
        chunk_filter_scratch: dataset_chunk_filter_scratch(&file, &cmi_ds, 2),
        elem_size: 2,
        is_full_dataset: true,
    };
    let dqf_spec = RegionPlanSpec {
        chunks: dqf_chunks.as_deref(),
        chunk_index: dataset_chunk_index_profile(&file, &dqf_ds),
        chunk_filter_scratch: dataset_chunk_filter_scratch(&file, &dqf_ds, 1),
        elem_size: 1,
        is_full_dataset: true,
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
    let width = 48_usize;
    let height_px = 48_usize;
    let total_pixels = width * height_px;
    let longitude: Vec<_> = (0..width)
        .map(|col| {
            let lon = sub_bounds.west
                + (sub_bounds.east - sub_bounds.west) * (col as f64) / ((width - 1) as f64);
            let lam = (lon - (-75.0)).to_radians();
            (lam.sin(), lam.cos())
        })
        .collect();
    let grid_2w = RenderGrid {
        width,
        height_px,
        bounds: sub_bounds,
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
    let grid_1w = RenderGrid {
        workers: 1,
        ..grid_2w
    };

    let tile_grid = StreamTileGrid::new(0, ny, 0, nx, cmi_spec.chunks, 16, 16);
    assert_eq!(tile_grid.num_tiles(), 16);

    let rects_1w = compute_stream_tile_dest_rects(&grid_1w, tile_grid)
        .unwrap()
        .unwrap();
    let rects_2w = compute_stream_tile_dest_rects(&grid_2w, tile_grid)
        .unwrap()
        .unwrap();
    assert_eq!(rects_1w, rects_2w);
    let empty_tiles = rects_2w.iter().filter(|r| r.is_empty()).count();
    let scanned_pixels: usize = rects_2w
        .iter()
        .filter(|r| !r.is_empty())
        .map(|r| (r.row_end - r.row_start) * (r.col_end - r.col_start))
        .sum();
    assert!(
        empty_tiles >= 8,
        "expected majority of full-disk tiles to have 0 destination pixels, got {empty_tiles}/16 empty"
    );
    assert!(
        scanned_pixels < total_pixels * 3,
        "expected per-tile destination rectangles to avoid 16x full-frame scans, got {scanned_pixels} vs {}",
        total_pixels * 16
    );

    // Compare streamed per-rectangle rendering against whole-grid reference for both Visible & IR.
    let base_sched = plan_cmi_dqf_reads(cmi_spec, Some(dqf_spec), 0, ny, 0, nx, 2, budget).unwrap();
    let (base_cmi, base_dqf, _) = execute_cmi_dqf_reads(
        &cmi_ds,
        Some(&dqf_ds),
        Some(dqf_spec),
        ny,
        nx,
        0,
        ny,
        0,
        nx,
        &base_sched,
    )
    .unwrap();
    let ref_check = DqfCheck::from_source_with_stride(base_dqf.as_ref(), None, &grid_2w);

    let full_bitmask = read_dqf_bitmask(
        &dqf_ds,
        dqf_spec,
        0,
        ny,
        0,
        nx,
        &plan_dqf_bitmask(dqf_spec, 0, ny, 0, nx, 2, budget).unwrap(),
    )
    .unwrap();
    let bitmask_src = DqfSource::Bitmask(full_bitmask);
    let stream_check = DqfCheck::from_source_with_stride(Some(&bitmask_src), None, &grid_2w);

    for (visible, bpp) in [(true, 2_usize), (false, 4_usize)] {
        let mut ref_px = vec![0_u8; total_pixels * bpp];
        let ref_valid = render_samples_into::<false>(
            &mut ref_px,
            &base_cmi,
            &ref_check,
            &grid_2w,
            (0, ny, 0, nx),
            visible,
            total_pixels,
        )
        .unwrap();

        let (stream_px, stream_valid, reads_executed) = render_streamed_cmi_tiles(
            &cmi_ds,
            cmi_spec,
            0,
            ny,
            0,
            nx,
            16,
            16,
            budget,
            &stream_check,
            &grid_2w,
            total_pixels * bpp,
            visible,
            total_pixels,
        )
        .unwrap()
        .unwrap();
        assert_eq!(reads_executed, 16 - empty_tiles);
        assert_eq!(stream_valid, ref_valid);
        assert_eq!(stream_px, ref_px);
    }

    // Crop-miss detection on `compute_stream_tile_dest_rects`: `(20, 48, 20, 48)` clips projected
    // pixels of `sub_bounds` and must return `Ok(None)` so the frame renderer retries `(0, ny, 0, nx)`.
    let clipped_grid = RenderGrid {
        y_off: 20,
        x_off: 20,
        sub_ny: 28,
        sub_nx: 28,
        ..grid_2w
    };
    let clipped_tile_grid = StreamTileGrid::new(20, 48, 20, 48, cmi_spec.chunks, 16, 16);
    assert_eq!(
        compute_stream_tile_dest_rects(&clipped_grid, clipped_tile_grid).unwrap(),
        None
    );
}

fn encode_szip_8bit_raw_blocks(raw: &[u8], pixels_per_block: usize, scanline: usize) -> Vec<u8> {
    assert_eq!(raw.len() % scanline, 0);
    let mut bits = Vec::<u8>::new();
    let mut used = 0_u32;
    let mut push_bits = |val: u32, count: u32| {
        for bit in (0..count).rev() {
            if used.is_multiple_of(8) {
                bits.push(0);
            }
            let last = bits.len() - 1;
            bits[last] |= (((val >> bit) & 1) as u8) << (7 - (used % 8));
            used += 1;
        }
    };
    for line in raw.chunks(scanline) {
        for block in line.chunks(pixels_per_block) {
            push_bits(0b111, 3);
            for &sample in block {
                push_bits(u32::from(sample), 8);
            }
            for _ in block.len()..pixels_per_block {
                push_bits(0, 8);
            }
        }
    }
    let mut out = (raw.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(&bits);
    out
}

#[test]
fn szip_before_fletcher32_dqf_bounds_scratch_and_masks_rejected_pixels() {
    use hdf5_reader::checksum::fletcher32;
    use hdf5_reader::messages::filter_pipeline::{
        FilterDescription, FILTER_DEFLATE, FILTER_FLETCHER32, FILTER_SHUFFLE, FILTER_SZIP,
    };

    let filter = |id: u16, client_data: Vec<u32>| FilterDescription {
        id,
        name: None,
        client_data,
    };

    // 1. Decode-order scratch math: `Fletcher32` runs first on `stored_chunk_bytes` (`S -> S - 4`),
    //    and `SZIP` runs second while `Fletcher32`'s `S - 4` buffer remains live.
    let szip_8 = filter(FILTER_SZIP, vec![128 | 8, 16, 8, 16]);
    let szip_32 = filter(FILTER_SZIP, vec![128 | 8, 16, 32, 16]);
    let fletcher = filter(FILTER_FLETCHER32, vec![]);
    let shuffle = filter(FILTER_SHUFFLE, vec![]);
    let deflate = filter(FILTER_DEFLATE, vec![4]);
    assert_eq!(
        chunk_filter_scratch_for_stored_chunk(
            &[szip_8.clone(), fletcher.clone()],
            0,
            256,
            Some(270),
        ),
        ChunkFilterScratch::BoundedBytes(266 + 256 + 16 * std::mem::size_of::<u32>())
    );
    assert_eq!(
        chunk_filter_scratch_for_stored_chunk(
            &[szip_32.clone(), fletcher.clone()],
            0,
            1024,
            Some(404),
        ),
        ChunkFilterScratch::BoundedBytes(400 + 1024 * 2)
    );
    assert_eq!(
        chunk_filter_scratch_for_stored_chunk(
            &[shuffle, szip_8.clone(), fletcher.clone()],
            0,
            256,
            Some(124),
        ),
        ChunkFilterScratch::BoundedBytes(512)
    );
    // `SZIP -> DEFLATE` is `Unbounded` when `stored_chunk_bytes` is unknown, and bounded by
    // `deflate::decompress_bounded`'s `stored * 1032 + 64` cap plus `SZIP` output + scanline
    // workspace when `stored_chunk_bytes` is verified.
    assert_eq!(
        chunk_filter_scratch_for_stored_chunk(&[szip_8.clone(), deflate.clone()], 0, 256, None),
        ChunkFilterScratch::Unbounded
    );
    assert_eq!(
        chunk_filter_scratch_for_stored_chunk(&[szip_8, deflate], 0, 256, Some(120)),
        ChunkFilterScratch::BoundedBytes((120 * 1032 + 64) + 256 + 16 * std::mem::size_of::<u32>())
    );

    // 2. End-to-end GOES render with `DQF` declaring `[SZIP, Fletcher32]` (`filter_mask = 0`):
    //    cells with `DQF = 2` MUST render transparent (`alpha == 0`), matching an unfiltered `DQF`.
    let ny = 64;
    let nx = 64;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_vals: Vec<i16> = (0..(ny * nx))
        .map(|i| 250 + ((i * 29 + 7) % 850) as i16)
        .collect();
    let dqf_vals: Vec<u8> = (0..(ny * nx))
        .map(|i| if i % 4 == 0 { 2 } else { 0 })
        .collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };

    let h5_no_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        None,
        -75.0,
    );
    let h5_ref_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: &[],
            chunks: pack_u8_btree_chunks(&dqf_vals, ny, nx, 16, 16, 255, |_, _, raw| (0, raw)),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let szip_fletcher_pipeline: &[(u16, &[u32])] = &[
        (FILTER_SZIP, &[128 | 8, 16, 8, 16]),
        (FILTER_FLETCHER32, &[]),
    ];
    let h5_szip_fletcher_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: szip_fletcher_pipeline,
            chunks: pack_u8_btree_chunks(&dqf_vals, ny, nx, 16, 16, 255, |_, _, raw| {
                let mut encoded = encode_szip_8bit_raw_blocks(&raw, 16, 16);
                let csum = fletcher32(&encoded);
                encoded.extend_from_slice(&csum.to_le_bytes());
                (0, encoded)
            }),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );

    let parsed =
        Hdf5File::from_bytes_with_options(&h5_szip_fletcher_dqf, hdf5_open_options()).unwrap();
    let dqf_ds = parsed.dataset("DQF").unwrap();
    assert_eq!(
        inspect_dataset_region_chunk_filter_scratch(&parsed, &dqf_ds, 1, 0, ny, 0, nx),
        RegionFilterInspection::Verified(ChunkFilterScratch::BoundedBytes(586))
    );

    for (channel, alpha_stride, alpha_offset) in [("visible", 2_usize, 1_usize), ("infrared", 4, 3)]
    {
        let (no_dqf_png, no_dqf_cov, _) =
            render_goes_frame(&h5_no_dqf, bounds, channel, 4096).unwrap();
        let (ref_png, ref_cov, _) = render_goes_frame(&h5_ref_dqf, bounds, channel, 4096).unwrap();
        let (got_png, got_cov, _) =
            render_goes_frame(&h5_szip_fletcher_dqf, bounds, channel, 4096).unwrap();
        let (owned_png, owned_cov, _) =
            render_goes_frame_owned(h5_szip_fletcher_dqf.clone(), bounds, channel, 4096).unwrap();

        assert!(ref_cov < no_dqf_cov);
        assert_eq!(got_cov, ref_cov);
        assert_eq!(owned_cov, ref_cov);

        let (_, no_dqf_px) = decode_test_png(&no_dqf_png);
        let (ref_hdr, ref_px) = decode_test_png(&ref_png);
        let (got_hdr, got_px) = decode_test_png(&got_png);
        let (_, owned_px) = decode_test_png(&owned_png);
        assert_eq!(got_hdr, ref_hdr);
        assert_eq!(got_px, ref_px);
        assert_eq!(owned_px, ref_px);

        let masked_transparent = no_dqf_px
            .chunks_exact(alpha_stride)
            .zip(got_px.chunks_exact(alpha_stride))
            .filter(|(unmasked, masked)| unmasked[alpha_offset] == 255 && masked[alpha_offset] == 0)
            .count();
        assert!(
            masked_transparent > 0,
            "expected DQF=2 cells to render transparent for channel {channel}"
        );
    }
}

#[test]
fn crop_readable_dqf_is_never_dropped_for_unmasked_full_window_plans() {
    // 1. Contiguous crop expansion (`plan_goes_render_window_with_full_specs`, `decode.rs:2669`):
    //    `crop_has_readable_dqf == true` while `dqf_full == None` must NOT select `CmiOnly` full-window.
    let cmi_contig = RegionPlanSpec {
        chunks: None,
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 2,
        is_full_dataset: false,
    };
    let cmi_contig_full = RegionPlanSpec {
        is_full_dataset: true,
        ..cmi_contig
    };
    let dqf_crop = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: false,
    };
    let (win_expand, sched_expand) = plan_goes_render_window_with_full_specs(
        cmi_contig,
        cmi_contig_full,
        Some(dqf_crop),
        None,
        true,
        4096,
        4096,
        0,
        3600,
        0,
        4096,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert_eq!(win_expand, (0, 3600, 0, 4096));
    assert!(
        !matches!(sched_expand, PairReadSchedule::CmiOnly(_)),
        "expected crop DQF mask to be retained instead of CmiOnly full expansion, got {sched_expand:?}"
    );

    // 2. Fallback 2 (`plan_cmi_dqf_for_window_with_full_specs`, `decode.rs:2562`):
    //    When paired crop residency exceeds `max_peak_bytes` (e.g. 96 MiB CMI crop + 96 MiB DQF crop
    //    under a 150 MiB ceiling) while 128 MiB full CMI alone fits `RawFull` (`CmiOnly`),
    //    `dqf_full == None` must NOT take Fallback 2's unmasked `CmiOnly` full-window plan — it
    //    must fall through to Fallback 3 (`CompactDqf`) and retain the crop quality mask!
    let cmi_chunked_crop = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let cmi_chunked_full = RegionPlanSpec {
        is_full_dataset: true,
        ..cmi_chunked_crop
    };
    let dqf_large_crop = RegionPlanSpec {
        chunks: Some(&[256, 256]),
        chunk_index: ChunkIndexProfile::direct(),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 8,
        is_full_dataset: false,
    };
    let tight_pair_budget = ReadBudget {
        parallel_total_bytes: 128 * 1024 * 1024,
        parallel_scratch_bytes: 32 * 1024 * 1024,
        serial_slice_peak_bytes: 128 * 1024 * 1024,
        max_peak_bytes: 150 * 1024 * 1024,
    };
    // Sanity check: without DQF, full 4096 x 4096 f64 (128 MiB) fits `RawFull` under 150 MiB.
    assert!(matches!(
        plan_cmi_dqf_reads(
            cmi_chunked_full,
            None,
            0,
            4096,
            0,
            4096,
            4,
            tight_pair_budget
        )
        .unwrap(),
        PairReadSchedule::CmiOnly(ReadPlan::RawFull { .. })
    ));
    let (win_fb, sched_fb) = plan_cmi_dqf_for_window_with_full_specs(
        cmi_chunked_crop,
        cmi_chunked_full,
        Some(dqf_large_crop),
        None,
        4096,
        4096,
        0,
        3072,
        0,
        4096,
        4,
        tight_pair_budget,
    )
    .unwrap();
    assert_eq!(win_fb, (0, 3072, 0, 4096));
    assert!(
        matches!(
            sched_fb,
            PairReadSchedule::CompactDqf {
                dqf_window: DqfReadWindow::SameAsCmi,
                ..
            }
        ),
        "expected CompactDqf crop fallback preserving DQF rather than CmiOnly full window, got {sched_fb:?}"
    );

    // 3. End-to-end render: contiguous `CMI` on a `256 x 256` (`65,536`-cell) grid with a >50%
    //    crop where crop `DQF` chunks skip `Filter(32000)` (`dqf_crop = Some`) while far-corner
    //    chunk `(3, 3)` (`[192..256, 192..256)`) leaves `Filter(32000)` active (`dqf_full = None`).
    //    `DQF = 2` inside the crop must still mask out pixels!
    let ny = 256;
    let nx = 256;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.014 + 0.028 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.110 - 0.040 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_vals: Vec<i16> = (0..(ny * nx))
        .map(|i| 300 + ((i * 19 + 5) % 700) as i16)
        .collect();
    let dqf_vals: Vec<u8> = (0..(ny * nx))
        .map(|i| if i % 3 == 0 { 2 } else { 0 })
        .collect();
    // Covers >50% of this 256x256 contiguous CMI grid inside `[0..192, 0..192)` while excluding chunk `(3, 3)`.
    let crop_bounds = Bounds {
        west: -80.1,
        east: -72.6,
        south: 28.0,
        north: 39.8,
    };
    let h5_no_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Contiguous {
            values: &cmi_vals,
            scale: 0.001,
            offset: 0.0,
        },
        None,
        -75.0,
    );
    let h5_crop_masked = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Contiguous {
            values: &cmi_vals,
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (64, 64),
            filters: &[(32_000, &[])],
            chunks: pack_u8_btree_chunks(&dqf_vals, ny, nx, 64, 64, 255, |cr, cc, raw| {
                if cr == 3 && cc == 3 {
                    (0, vec![0xde, 0xad, 0xbe, 0xef])
                } else {
                    (0b01, raw)
                }
            }),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let (_, cov_unmasked, _) = render_goes_frame(&h5_no_dqf, crop_bounds, "visible", 4096).unwrap();
    let (_, cov_masked, _) =
        render_goes_frame(&h5_crop_masked, crop_bounds, "visible", 4096).unwrap();
    assert!(
        cov_masked < cov_unmasked,
        "expected crop DQF mask to reject DQF=2 pixels ({cov_masked} vs {cov_unmasked})"
    );
}

#[test]
fn large_fixed_array_direct_inspection_applies_skipped_filter_dqf_while_unverified_btree_dqf_rejects(
) {
    use hdf5_reader::messages::filter_pipeline::{FILTER_DEFLATE, FILTER_SZIP};
    use std::io::Write;

    // (a) `> 65,536`-chunk `FixedArray` (`260 x 260 = 67,600` chunks of `2 x 2` = `520 x 520` grid)
    //     where both `CMI` and `DQF` declare optional unsupported filter `32000` skipped on every
    //     chunk (`filter_mask = 0b01`), tested on BOTH unpaged (`page_bits = 0`) and paged
    //     (`page_bits = 10`, 1,024 entries/page) FixedArray layouts across cropped, full-grid, and
    //     tight-budget streamed tile renders.
    let ny = 520_usize;
    let nx = 520_usize;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_u8: Vec<u8> = (0..(ny * nx))
        .map(|i| 40 + (((i / 2) * 13 + (i / (2 * nx)) * 7) % 180) as u8)
        .collect();
    let dqf_u8: Vec<u8> = (0..(ny * nx))
        .map(|i| {
            let r = i / nx;
            let c = i % nx;
            if ((r / 16) + (c / 16)).is_multiple_of(2) {
                2
            } else {
                0
            }
        })
        .collect();
    let crop_bounds = Bounds {
        west: -76.5,
        east: -73.5,
        south: 33.0,
        north: 37.0,
    };
    let full_bounds = Bounds {
        west: -78.5,
        east: -71.5,
        south: 29.0,
        north: 41.0,
    };

    let cmi_ref_chunks = pack_u8_btree_chunks(&cmi_u8, ny, nx, 2, 2, 255, |_, _, raw| (0, raw));
    let dqf_ref_chunks = pack_u8_btree_chunks(&dqf_u8, ny, nx, 2, 2, 255, |_, _, raw| (0, raw));
    assert_eq!(cmi_ref_chunks.len(), 67_600);

    let h5_no_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (2, 2),
            filters: &[],
            chunks: cmi_ref_chunks.clone(),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 0 }),
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        None,
        -75.0,
    );
    let h5_ref_masked = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (2, 2),
            filters: &[],
            chunks: cmi_ref_chunks,
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 0 }),
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        Some(TestChunkedU8Dataset {
            chunk_dims: (2, 2),
            filters: &[],
            chunks: dqf_ref_chunks,
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 0 }),
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );

    let (_, no_dqf_crop_cov, _) =
        render_goes_frame(&h5_no_dqf, crop_bounds, "visible", 4096).unwrap();
    let (ref_crop_png, ref_crop_cov, _) =
        render_goes_frame(&h5_ref_masked, crop_bounds, "visible", 4096).unwrap();
    let (_, no_dqf_full_cov, _) =
        render_goes_frame(&h5_no_dqf, full_bounds, "infrared", 4096).unwrap();
    let (ref_full_png, ref_full_cov, _) =
        render_goes_frame(&h5_ref_masked, full_bounds, "infrared", 4096).unwrap();
    let stream_bounds = Bounds {
        west: -150.0,
        east: 0.0,
        south: -60.0,
        north: 60.0,
    };
    let (_, no_dqf_stream_cov, _) =
        render_goes_frame(&h5_no_dqf, stream_bounds, "infrared", 1024).unwrap();
    let (ref_stream_png, ref_stream_cov, _) =
        render_goes_frame(&h5_ref_masked, stream_bounds, "infrared", 1024).unwrap();
    assert!(ref_crop_cov < no_dqf_crop_cov);
    assert!(ref_full_cov < no_dqf_full_cov);
    assert!(ref_stream_cov < no_dqf_stream_cov);

    let cmi_skipped_chunks =
        pack_u8_btree_chunks(&cmi_u8, ny, nx, 2, 2, 255, |_, _, raw| (0b01, raw));
    let dqf_skipped_chunks =
        pack_u8_btree_chunks(&dqf_u8, ny, nx, 2, 2, 255, |_, _, raw| (0b01, raw));
    let optional_unknown: &[(u16, &[u32])] = &[(32_000, &[])];

    for page_bits in [0_u8, 10_u8] {
        let h5_fa = build_filtered_goes_hdf5(
            &x_axis,
            &y_axis,
            TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
                chunk_dims: (2, 2),
                filters: optional_unknown,
                chunks: cmi_skipped_chunks.clone(),
                use_single_chunk_layout: false,
                index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits }),
                fill: 255,
                scale: 0.005,
                offset: 0.0,
            }),
            Some(TestChunkedU8Dataset {
                chunk_dims: (2, 2),
                filters: optional_unknown,
                chunks: dqf_skipped_chunks.clone(),
                use_single_chunk_layout: false,
                index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits }),
                fill: 255,
                scale: 1.0,
                offset: 0.0,
            }),
            -75.0,
        );

        let parsed = Hdf5File::from_bytes_with_options(&h5_fa, hdf5_open_options()).unwrap();
        let cmi_ds = parsed.dataset("CMI").unwrap();
        let dqf_ds = parsed.dataset("DQF").unwrap();
        // Sub-region (`100 x 100 = 10,000 <= 65,536` chunks) succeeds in single-region direct inspection,
        // while full-grid (`67,600 > 65,536` chunks) hits `InspectionCapExceeded` and succeeds via tiled inspection!
        assert_eq!(
            inspect_dataset_region_chunk_filter_scratch(&parsed, &dqf_ds, 1, 160, 360, 160, 360),
            RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer)
        );
        assert_eq!(
            inspect_dataset_region_chunk_filter_scratch(&parsed, &dqf_ds, 1, 0, ny, 0, nx),
            RegionFilterInspection::InspectionCapExceeded
        );
        assert_eq!(
            inspect_dataset_region_with_tile_fallback(&parsed, &dqf_ds, 1, 0, ny, 0, nx),
            RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer)
        );

        let (got_crop_png, got_crop_cov, _) =
            render_goes_frame(&h5_fa, crop_bounds, "visible", 4096).unwrap();
        assert_eq!(got_crop_cov, ref_crop_cov);
        assert_eq!(
            decode_test_png(&got_crop_png),
            decode_test_png(&ref_crop_png)
        );

        // `stream_bounds` projects beyond the limb at the corners, so `needed_source_window`
        // selects the full `(0, 520, 0, 520)` grid (`270,400` B raw CMI). Under a `290,000`-byte
        // ceiling, BOTH ordinary (`Concurrent` / `Sequential`) and `CompactDqf` planning fail
        // (`>= 316,488` B required to hold the DQF bitmask + retained caches + whole-grid CMI),
        // while `plan_streamed_cmi_render_with_full_specs` fits (`~263 KiB`) and renders cleanly!
        let tight_stream_budget = ReadBudget {
            parallel_total_bytes: 0,
            parallel_scratch_bytes: 0,
            serial_slice_peak_bytes: 128 * 1024,
            max_peak_bytes: 290_000,
        };
        let (stream_w, stream_h) = render_dimensions(stream_bounds, 2.0, 1024);
        let semi_major = 6_378_137.0_f64;
        let semi_minor = 6_356_752.314_14_f64;
        let geom = ProjectionGeom {
            e2: (semi_major * semi_major - semi_minor * semi_minor) / (semi_major * semi_major),
            ratio_sq: (semi_minor / semi_major).powi(2),
            inv_ratio_sq: (semi_major / semi_minor).powi(2),
            semi_minor,
            r_sat: semi_major + 35_786_023.0,
            sweep_y: false,
        };
        let x_lk = AxisLookup::new_without_table(&x_axis, false);
        let y_lk = AxisLookup::new_without_table(&y_axis, true);
        let stream_lons: Vec<_> = (0..stream_w)
            .map(|col| {
                let lon = stream_bounds.west
                    + (stream_bounds.east - stream_bounds.west) * (col as f64)
                        / ((stream_w - 1) as f64);
                let lam = (lon - (-75.0)).to_radians();
                (lam.sin(), lam.cos())
            })
            .collect();
        assert_eq!(
            needed_source_window(
                stream_bounds,
                -75.0,
                stream_w,
                stream_h,
                ny,
                nx,
                &stream_lons,
                &x_lk,
                &y_lk,
                &geom,
            ),
            (0, ny, 0, nx)
        );
        let cmi_fa_chunks = cmi_ds.chunks();
        let dqf_fa_chunks = dqf_ds.chunks();
        let cmi_fa_spec = RegionPlanSpec {
            chunks: cmi_fa_chunks.as_deref(),
            chunk_index: dataset_chunk_index_profile(&parsed, &cmi_ds),
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 1,
            is_full_dataset: true,
        };
        let dqf_fa_spec = RegionPlanSpec {
            chunks: dqf_fa_chunks.as_deref(),
            chunk_index: dataset_chunk_index_profile(&parsed, &dqf_ds),
            chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
            elem_size: 1,
            is_full_dataset: true,
        };
        assert!(
            plan_goes_render_window_with_full_specs(
                cmi_fa_spec,
                cmi_fa_spec,
                Some(dqf_fa_spec),
                Some(dqf_fa_spec),
                false,
                ny,
                nx,
                0,
                ny,
                0,
                nx,
                4,
                tight_stream_budget,
            )
            .is_err(),
            "expected ordinary and CompactDqf planning to fail under tight_stream_budget"
        );
        let (planned_win, planned_stream) = plan_streamed_cmi_render_with_full_specs(
            cmi_fa_spec,
            cmi_fa_spec,
            Some(dqf_fa_spec),
            Some(dqf_fa_spec),
            ny,
            nx,
            0,
            ny,
            0,
            nx,
            stream_w * stream_h * 4,
            4,
            tight_stream_budget,
        )
        .expect("expected streamed CMI+DQF planner to fit tight_stream_budget");
        assert_eq!(planned_win, (0, ny, 0, nx));
        assert!(planned_stream.peak_bytes <= tight_stream_budget.max_peak_bytes);

        let (got_stream_png, got_stream_cov, _) = render_goes_frame_with_budget(
            &h5_fa,
            stream_bounds,
            "infrared",
            1024,
            tight_stream_budget,
        )
        .unwrap();
        assert_eq!(got_stream_cov, ref_stream_cov);
        assert_eq!(
            decode_test_png(&got_stream_png),
            decode_test_png(&ref_stream_png)
        );

        let (got_full_png, got_full_cov, _) =
            render_goes_frame_owned(h5_fa, full_bounds, "infrared", 4096).unwrap();
        assert_eq!(got_full_cov, ref_full_cov);
        assert_eq!(
            decode_test_png(&got_full_png),
            decode_test_png(&ref_full_png)
        );
    }

    // (b) Actively unsupported `DQF` filter on a `> 65,536`-chunk `FixedArray` (`filter_mask = 0`
    //     so `hdf5-reader` itself fails `read_slice`): `CMI` still renders unmasked, matching `main`.
    let dqf_active_bad = pack_u8_btree_chunks(&dqf_u8, ny, nx, 2, 2, 255, |_, _, _| {
        (0, vec![0xde, 0xad, 0xbe, 0xef])
    });
    let h5_fa_active_bad_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (2, 2),
            filters: optional_unknown,
            chunks: cmi_skipped_chunks,
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 10 }),
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        Some(TestChunkedU8Dataset {
            chunk_dims: (2, 2),
            filters: optional_unknown,
            chunks: dqf_active_bad,
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 10 }),
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let parsed_bad =
        Hdf5File::from_bytes_with_options(&h5_fa_active_bad_dqf, hdf5_open_options()).unwrap();
    let bad_dqf_ds = parsed_bad.dataset("DQF").unwrap();
    assert!(bad_dqf_ds.read_raw_bytes().is_err());
    assert_eq!(
        inspect_dataset_region_with_tile_fallback(&parsed_bad, &bad_dqf_ds, 1, 0, ny, 0, nx),
        RegionFilterInspection::ReaderUnsupported
    );
    let (_, active_bad_cov, _) =
        render_goes_frame(&h5_fa_active_bad_dqf, full_bounds, "infrared", 4096).unwrap();
    assert_eq!(active_bad_cov, no_dqf_full_cov);

    // (c1) Unverified oversized B-tree v1 `DQF` (`520` leaf nodes + 1 root = `521 > 512` nodes)
    //      declaring optional `Filter(32000)` skipped on every chunk (`filter_mask = 0b01`) where
    //      `hdf5-reader` 0.13.0 CAN decode `DQF` and every cell has `DQF = 2`: must NEVER silently
    //      drop `DQF` to return unscreened pixels!
    let bt_ny = 64_usize;
    let bt_nx = 520_usize;
    let bt_x: Vec<f64> = (0..bt_nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((bt_nx - 1) as f64))
        .collect();
    let bt_y: Vec<f64> = (0..bt_ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((bt_ny - 1) as f64))
        .collect();
    let bt_cmi = vec![600_i16; bt_ny * bt_nx];
    let bt_dqf_all_rejected = vec![2_u8; bt_ny * bt_nx];
    let h5_oversized_btree_dqf = build_filtered_goes_hdf5(
        &bt_x,
        &bt_y,
        TestCmiSpec::I16Implicit {
            values: &bt_cmi,
            chunk_dims: (64, 65),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (64, 1),
            filters: optional_unknown,
            chunks: pack_u8_btree_chunks(
                &bt_dqf_all_rejected,
                bt_ny,
                bt_nx,
                64,
                1,
                255,
                |_, _, raw| (0b01, raw),
            ),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::BTreeV1MultiLeaf),
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let parsed_bt =
        Hdf5File::from_bytes_with_options(&h5_oversized_btree_dqf, hdf5_open_options()).unwrap();
    let bt_dqf_ds = parsed_bt.dataset("DQF").unwrap();
    // Prove `hdf5-reader` itself CAN decode this `DQF` (all 2s), so dropping it would be an
    // output-integrity regression relative to `origin/main`!
    assert_eq!(bt_dqf_ds.read_raw_bytes().unwrap(), bt_dqf_all_rejected);
    assert_eq!(
        inspect_dataset_region_with_tile_fallback(&parsed_bt, &bt_dqf_ds, 1, 0, bt_ny, 0, bt_nx),
        RegionFilterInspection::InspectionCapExceeded
    );
    assert_eq!(
        verify_btree_dataset_regions_for_render(
            &parsed_bt, &bt_dqf_ds, 1, 0, bt_ny, 0, bt_nx, bt_ny, bt_nx,
        )
        .map(|(crop, full, _)| (crop, full)),
        Some((
            RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer),
            RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer),
        ))
    );
    assert!(render_goes_frame(&h5_oversized_btree_dqf, full_bounds, "visible", 4096).is_err());
    assert!(render_goes_frame_owned(h5_oversized_btree_dqf, full_bounds, "visible", 4096).is_err());

    // (c1b) `64 x 520` (`521 > 512` B-tree v1 nodes) with alternating `DQF = 0` and `DQF = 2`
    //       columns and skipped optional `Filter(32000)` (`filter_mask = 0b01`) on BOTH `CMI` and
    //       `DQF`: bounded B-tree verification admits and masks the frame so accepted (`0`) and
    //       rejected (`2`) pixels match reference masked rendering bit-for-bit!
    let bt_cmi_u8: Vec<u8> = (0..(bt_ny * bt_nx))
        .map(|i| 45 + ((i * 17 + 11) % 180) as u8)
        .collect();
    let bt_dqf_alternating: Vec<u8> = (0..(bt_ny * bt_nx))
        .map(|i| if (i % bt_nx).is_multiple_of(2) { 0 } else { 2 })
        .collect();
    let h5_bt_unmasked_ref = build_filtered_goes_hdf5(
        &bt_x,
        &bt_y,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (64, 65),
            filters: &[],
            chunks: pack_u8_btree_chunks(&bt_cmi_u8, bt_ny, bt_nx, 64, 65, 255, |_, _, raw| {
                (0, raw)
            }),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        None,
        -75.0,
    );
    let h5_bt_masked_ref = build_filtered_goes_hdf5(
        &bt_x,
        &bt_y,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (64, 65),
            filters: &[],
            chunks: pack_u8_btree_chunks(&bt_cmi_u8, bt_ny, bt_nx, 64, 65, 255, |_, _, raw| {
                (0, raw)
            }),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        Some(TestChunkedU8Dataset {
            chunk_dims: (64, 65),
            filters: &[],
            chunks: pack_u8_btree_chunks(
                &bt_dqf_alternating,
                bt_ny,
                bt_nx,
                64,
                65,
                255,
                |_, _, raw| (0, raw),
            ),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let h5_bt_521_masked = build_filtered_goes_hdf5(
        &bt_x,
        &bt_y,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (64, 1),
            filters: optional_unknown,
            chunks: pack_u8_btree_chunks(&bt_cmi_u8, bt_ny, bt_nx, 64, 1, 255, |_, _, raw| {
                (0b01, raw)
            }),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::BTreeV1MultiLeaf),
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        Some(TestChunkedU8Dataset {
            chunk_dims: (64, 1),
            filters: optional_unknown,
            chunks: pack_u8_btree_chunks(
                &bt_dqf_alternating,
                bt_ny,
                bt_nx,
                64,
                1,
                255,
                |_, _, raw| (0b01, raw),
            ),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::BTreeV1MultiLeaf),
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let (bt_unmasked_png, bt_unmasked_cov, _) =
        render_goes_frame(&h5_bt_unmasked_ref, full_bounds, "visible", 4096).unwrap();
    let (bt_ref_png, bt_ref_cov, _) =
        render_goes_frame(&h5_bt_masked_ref, full_bounds, "visible", 4096).unwrap();
    let (bt_got_png, bt_got_cov, _) =
        render_goes_frame(&h5_bt_521_masked, full_bounds, "visible", 4096).unwrap();
    let (bt_owned_png, bt_owned_cov, _) =
        render_goes_frame_owned(h5_bt_521_masked, full_bounds, "visible", 4096).unwrap();
    assert!(bt_ref_cov > 0.01 && bt_ref_cov < bt_unmasked_cov);
    assert_eq!(bt_got_cov, bt_ref_cov);
    assert_eq!(bt_owned_cov, bt_ref_cov);
    let (_, bt_unmasked_px) = decode_test_png(&bt_unmasked_png);
    let (bt_ref_hdr, bt_ref_px) = decode_test_png(&bt_ref_png);
    let (bt_got_hdr, bt_got_px) = decode_test_png(&bt_got_png);
    let (_, bt_owned_px) = decode_test_png(&bt_owned_png);
    assert_eq!(bt_got_hdr, bt_ref_hdr);
    assert_eq!(bt_got_px, bt_ref_px);
    assert_eq!(bt_owned_px, bt_ref_px);
    assert!(bt_got_px.as_chunks::<2>().0.iter().any(|px| px[1] == 255));
    assert!(bt_unmasked_px
        .as_chunks::<2>()
        .0
        .iter()
        .zip(bt_got_px.as_chunks::<2>().0)
        .any(|(u, m)| u[1] == 255 && m[1] == 0));

    // (c1c) B-tree v1 exceeding `MAX_VERIFIED_BTREE_NODES` (`16,384` leaves + 1 root = `16,385`
    //       nodes) on `DQF` with skipped `Filter(32000)` and alternating `0` / `2` columns fails
    //       closed with an explicit `DQF` quality-mask admission refusal error.
    let huge_bt_ny = 2_usize;
    let huge_bt_nx = MAX_VERIFIED_BTREE_NODES;
    let huge_bt_x: Vec<f64> = (0..huge_bt_nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((huge_bt_nx - 1) as f64))
        .collect();
    let huge_bt_y = vec![0.14, -0.14];
    let huge_bt_cmi = vec![600_i16; huge_bt_ny * huge_bt_nx];
    let huge_bt_dqf: Vec<u8> = (0..(huge_bt_ny * huge_bt_nx))
        .map(|i| {
            if (i % huge_bt_nx).is_multiple_of(2) {
                0
            } else {
                2
            }
        })
        .collect();
    let h5_beyond_verified_btree_cap = build_filtered_goes_hdf5(
        &huge_bt_x,
        &huge_bt_y,
        TestCmiSpec::I16Implicit {
            values: &huge_bt_cmi,
            chunk_dims: (2, 1024),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (2, 1),
            filters: optional_unknown,
            chunks: pack_u8_btree_chunks(
                &huge_bt_dqf,
                huge_bt_ny,
                huge_bt_nx,
                2,
                1,
                255,
                |_, _, raw| (0b01, raw),
            ),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::BTreeV1MultiLeaf),
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let huge_err =
        render_goes_frame(&h5_beyond_verified_btree_cap, full_bounds, "visible", 4096).unwrap_err();
    let huge_owned_err =
        render_goes_frame_owned(h5_beyond_verified_btree_cap, full_bounds, "visible", 4096)
            .unwrap_err();
    assert!(
        huge_err.starts_with(DQF_ADMISSION_REFUSED_PREFIX),
        "expected DQF quality-mask admission refusal, got {huge_err:?}"
    );
    assert_eq!(huge_owned_err, huge_err);

    // (c2) `[SZIP, DEFLATE]` `DQF` (`64 x 64` with alternating `DQF = 0` and `DQF = 2` columns):
    //      verified from stored chunk byte sizes via `deflate::decompress_bounded`'s `1032x + 64`
    //      ceiling, rendering masked output within budget while failing closed with an explicit
    //      `DQF` quality-mask admission refusal when exceeding budget (or on `> 32`-stage
    //      `ReaderDecodableUnbounded` `DQF`).
    let szip_deflate: &[(u16, &[u32])] =
        &[(FILTER_SZIP, &[128 | 8, 16, 8, 16]), (FILTER_DEFLATE, &[6])];
    let small_x: Vec<f64> = (0..64).map(|i| -0.14 + 0.28 * (i as f64) / 63.0).collect();
    let small_y: Vec<f64> = (0..64).map(|i| 0.14 - 0.28 * (i as f64) / 63.0).collect();
    let small_cmi: Vec<i16> = (0..(64 * 64))
        .map(|i| 300 + ((i * 23 + 9) % 700) as i16)
        .collect();
    let small_dqf_alt: Vec<u8> = (0..(64_usize * 64))
        .map(|i| if (i % 64).is_multiple_of(2) { 0 } else { 2 })
        .collect();
    let h5_sd_no_dqf = build_filtered_goes_hdf5(
        &small_x,
        &small_y,
        TestCmiSpec::I16Implicit {
            values: &small_cmi,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        None,
        -75.0,
    );
    let h5_sd_ref_dqf = build_filtered_goes_hdf5(
        &small_x,
        &small_y,
        TestCmiSpec::I16Implicit {
            values: &small_cmi,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: &[],
            chunks: pack_u8_btree_chunks(&small_dqf_alt, 64, 64, 16, 16, 255, |_, _, raw| (0, raw)),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let h5_szip_deflate_dqf = build_filtered_goes_hdf5(
        &small_x,
        &small_y,
        TestCmiSpec::I16Implicit {
            values: &small_cmi,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: szip_deflate,
            chunks: pack_u8_btree_chunks(&small_dqf_alt, 64, 64, 16, 16, 255, |_, _, raw| {
                let szip_bytes = encode_szip_8bit_raw_blocks(&raw, 16, 16);
                let mut enc =
                    flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                enc.write_all(&szip_bytes).unwrap();
                (0, enc.finish().unwrap())
            }),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let parsed_sd =
        Hdf5File::from_bytes_with_options(&h5_szip_deflate_dqf, hdf5_open_options()).unwrap();
    let sd_dqf_ds = parsed_sd.dataset("DQF").unwrap();
    assert_eq!(sd_dqf_ds.read_raw_bytes().unwrap(), small_dqf_alt);
    let sd_scratch =
        match inspect_dataset_region_with_tile_fallback(&parsed_sd, &sd_dqf_ds, 1, 0, 64, 0, 64) {
            RegionFilterInspection::Verified(ChunkFilterScratch::BoundedBytes(bytes)) => bytes,
            other => panic!("expected BoundedBytes scratch for [SZIP, DEFLATE] DQF, got {other:?}"),
        };
    assert!(sd_scratch > 32 * 1024 && sd_scratch < 512 * 1024);

    let (sd_unmasked_png, sd_unmasked_cov, _) =
        render_goes_frame(&h5_sd_no_dqf, full_bounds, "visible", 4096).unwrap();
    let (sd_ref_png, sd_ref_cov, _) =
        render_goes_frame(&h5_sd_ref_dqf, full_bounds, "visible", 4096).unwrap();
    let (sd_got_png, sd_got_cov, _) =
        render_goes_frame(&h5_szip_deflate_dqf, full_bounds, "visible", 4096).unwrap();
    let (sd_owned_png, sd_owned_cov, _) =
        render_goes_frame_owned(h5_szip_deflate_dqf.clone(), full_bounds, "visible", 4096).unwrap();
    assert!(sd_ref_cov > 0.01 && sd_ref_cov < sd_unmasked_cov);
    assert_eq!(sd_got_cov, sd_ref_cov);
    assert_eq!(sd_owned_cov, sd_ref_cov);
    let (_, sd_unmasked_px) = decode_test_png(&sd_unmasked_png);
    let (_, sd_ref_px) = decode_test_png(&sd_ref_png);
    let (_, sd_got_px) = decode_test_png(&sd_got_png);
    let (_, sd_owned_px) = decode_test_png(&sd_owned_png);
    assert_eq!(sd_got_px, sd_ref_px);
    assert_eq!(sd_owned_px, sd_ref_px);
    assert!(sd_got_px.as_chunks::<2>().0.iter().any(|px| px[1] == 255));
    assert!(sd_unmasked_px
        .as_chunks::<2>()
        .0
        .iter()
        .zip(sd_got_px.as_chunks::<2>().0)
        .any(|(u, m)| u[1] == 255 && m[1] == 0));

    // Over-budget `[SZIP, DEFLATE]` `DQF`: `32 KiB` ceiling fits `h5_sd_no_dqf` (`CMI` alone is
    // `8 KiB`), while `[SZIP, DEFLATE]` `DQF` (`> 32 KiB` intermediate DEFLATE bound) fails closed
    // with an explicit `DQF` quality-mask admission refusal error!
    let below_sd_scratch_budget = ReadBudget {
        parallel_total_bytes: 0,
        parallel_scratch_bytes: 0,
        serial_slice_peak_bytes: 32 * 1024,
        max_peak_bytes: 32 * 1024,
    };
    assert!(render_goes_frame_with_budget(
        &h5_sd_no_dqf,
        full_bounds,
        "visible",
        256,
        below_sd_scratch_budget,
    )
    .is_ok());
    let sd_budget_err = render_goes_frame_with_budget(
        &h5_szip_deflate_dqf,
        full_bounds,
        "visible",
        256,
        below_sd_scratch_budget,
    )
    .unwrap_err();
    assert!(
        sd_budget_err.starts_with(DQF_ADMISSION_REFUSED_PREFIX),
        "expected DQF quality-mask admission refusal on over-budget [SZIP, DEFLATE], got {sd_budget_err:?}"
    );

    // Truly `ReaderDecodableUnbounded` `DQF` (`[SZIP, SZIP]` active with `filter_mask = 0`:
    // `hdf5-reader` 0.13.0 decodes it cleanly at runtime, while outer `SZIP` declares its output
    // length inside the compressed header without any input-size bound below 4 GiB): fails closed
    // with an explicit `DQF` quality-mask admission refusal error!
    let szip_twice: &[(u16, &[u32])] = &[
        (FILTER_SZIP, &[128 | 8, 16, 8, 16]),
        (FILTER_SZIP, &[128 | 8, 2, 8, 2]),
    ];
    let h5_szip_twice_dqf = build_filtered_goes_hdf5(
        &small_x,
        &small_y,
        TestCmiSpec::I16Implicit {
            values: &small_cmi,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: szip_twice,
            chunks: pack_u8_btree_chunks(&small_dqf_alt, 64, 64, 16, 16, 255, |_, _, raw| {
                let inner = encode_szip_8bit_raw_blocks(&raw, 16, 16);
                assert_eq!(inner.len() % 2, 0);
                let outer = encode_szip_8bit_raw_blocks(&inner, 2, 2);
                (0, outer)
            }),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let parsed_ss =
        Hdf5File::from_bytes_with_options(&h5_szip_twice_dqf, hdf5_open_options()).unwrap();
    let dqf_ss_ds = parsed_ss.dataset("DQF").unwrap();
    assert_eq!(dqf_ss_ds.read_raw_bytes().unwrap(), small_dqf_alt);
    assert_eq!(
        inspect_dataset_region_with_tile_fallback(&parsed_ss, &dqf_ss_ds, 1, 0, 64, 0, 64),
        RegionFilterInspection::ReaderDecodableUnbounded
    );
    let err_ss = render_goes_frame(&h5_szip_twice_dqf, full_bounds, "visible", 4096).unwrap_err();
    assert!(
        err_ss.starts_with(DQF_ADMISSION_REFUSED_PREFIX),
        "expected DQF quality-mask admission refusal on [SZIP, SZIP] pipeline, got {err_ss:?}"
    );
}

#[test]
fn large_fixed_array_input_sized_filters_keep_inspection_cap_and_verify_tiles() {
    use hdf5_reader::checksum::fletcher32;
    use hdf5_reader::messages::filter_pipeline::{FILTER_FLETCHER32, FILTER_SHUFFLE};

    let ny = 520_usize;
    let nx = 520_usize;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_vals: Vec<i16> = (0..(ny * nx))
        .map(|i| 300 + ((i * 19 + 5) % 700) as i16)
        .collect();
    let dqf_u8: Vec<u8> = (0..(ny * nx))
        .map(|i| if (i % nx).is_multiple_of(2) { 0 } else { 2 })
        .collect();
    let bounds = Bounds {
        west: -78.5,
        east: -71.5,
        south: 29.0,
        north: 41.0,
    };

    let h5_ref = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (65, 65),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (2, 2),
            filters: &[],
            chunks: pack_u8_btree_chunks(&dqf_u8, ny, nx, 2, 2, 255, |_, _, raw| (0, raw)),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 10 }),
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let (ref_png, ref_cov, _) = render_goes_frame(&h5_ref, bounds, "visible", 4096).unwrap();

    // 1. `> 65,536`-chunk (`67,600`) FixedArray with `Shuffle` and `Fletcher32` MUST NOT prematurely
    //    mark full-grid single-region inspection as `Verified(SingleBuffer)` — single-region
    //    inspection must return `InspectionCapExceeded` so tiled inspection verifies every chunk!
    let shuffle_pipeline: &[(u16, &[u32])] = &[(FILTER_SHUFFLE, &[])];
    let fletcher_pipeline: &[(u16, &[u32])] = &[(FILTER_FLETCHER32, &[])];

    let h5_shuffle = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (65, 65),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (2, 2),
            filters: shuffle_pipeline,
            chunks: pack_u8_btree_chunks(&dqf_u8, ny, nx, 2, 2, 255, |_, _, raw| (0, raw)),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 10 }),
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let h5_fletcher = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (65, 65),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (2, 2),
            filters: fletcher_pipeline,
            chunks: pack_u8_btree_chunks(&dqf_u8, ny, nx, 2, 2, 255, |_, _, mut raw| {
                let csum = fletcher32(&raw);
                raw.extend_from_slice(&csum.to_le_bytes());
                (0, raw)
            }),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 10 }),
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );

    for payload in [&h5_shuffle, &h5_fletcher] {
        let parsed = Hdf5File::from_bytes_with_options(payload, hdf5_open_options()).unwrap();
        let dqf_ds = parsed.dataset("DQF").unwrap();
        assert_eq!(
            inspect_dataset_region_chunk_filter_scratch(&parsed, &dqf_ds, 1, 0, ny, 0, nx),
            RegionFilterInspection::InspectionCapExceeded
        );
        assert_eq!(
            inspect_dataset_region_with_tile_fallback(&parsed, &dqf_ds, 1, 0, ny, 0, nx),
            RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer)
        );
        let (got_png, got_cov, _) = render_goes_frame(payload, bounds, "visible", 4096).unwrap();
        assert_eq!(got_cov, ref_cov);
        assert_eq!(decode_test_png(&got_png), decode_test_png(&ref_png));
    }

    // 2. Oversized stored chunk in tile #2 (`(259, 259)`, linear index `67,599 >= 65,536`) under
    //    `Shuffle`: tiled inspection catches the `96 KiB` stored payload instead of assuming `4 B`!
    let h5_inflated_shuffle = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (65, 65),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (2, 2),
            filters: shuffle_pipeline,
            chunks: pack_u8_btree_chunks(&dqf_u8, ny, nx, 2, 2, 255, |cr, cc, raw| {
                if cr == 259 && cc == 259 {
                    (0, vec![0_u8; 96 * 1024])
                } else {
                    (0, raw)
                }
            }),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 10 }),
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let parsed_inf =
        Hdf5File::from_bytes_with_options(&h5_inflated_shuffle, hdf5_open_options()).unwrap();
    let inf_dqf = parsed_inf.dataset("DQF").unwrap();
    assert_eq!(
        inspect_dataset_region_chunk_filter_scratch(&parsed_inf, &inf_dqf, 1, 0, ny, 0, nx),
        RegionFilterInspection::InspectionCapExceeded
    );
    assert_eq!(
        inspect_dataset_region_with_tile_fallback(&parsed_inf, &inf_dqf, 1, 0, ny, 0, nx),
        RegionFilterInspection::Verified(ChunkFilterScratch::BoundedBytes(96 * 1024))
    );
}

#[test]
fn compact_and_streamed_dqf_bitmask_allocation_failure_propagates_error() {
    let ny = 64_usize;
    let nx = 64_usize;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_vals: Vec<i16> = (0..(ny * nx))
        .map(|i| 300 + ((i * 31 + 7) % 800) as i16)
        .collect();
    let dqf_vals: Vec<u8> = (0..(ny * nx))
        .map(|i| if (i % nx).is_multiple_of(2) { 0 } else { 2 })
        .collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };

    let h5_no_dqf = build_test_goes_hdf5(
        &x_axis,
        &y_axis,
        &cmi_vals,
        None,
        Some((16, 16)),
        -75.0,
        "x",
    );
    let h5 = build_test_goes_hdf5(
        &x_axis,
        &y_axis,
        &cmi_vals,
        Some(&dqf_vals),
        Some((16, 16)),
        -75.0,
        "x",
    );
    let (_, unmasked_cov, _) = render_goes_frame(&h5_no_dqf, bounds, "visible", 256).unwrap();
    let (ref_png, ref_cov, _) = render_goes_frame(&h5, bounds, "visible", 256).unwrap();
    assert!(ref_cov < unmasked_cov);

    // 1. `CompactDqf` via `execute_cmi_dqf_reads` and frame render:
    //    `compact_budget` (`17 KiB`) cannot retain `8 KiB` CMI + `4 KiB` DQF + both 16-slot index
    //    caches (`19,008` B) simultaneously, so `plan_goes_render_window_with_full_specs` selects
    //    `CompactDqf` (`16,448` B).
    let compact_budget = ReadBudget {
        parallel_total_bytes: 0,
        parallel_scratch_bytes: 0,
        serial_slice_peak_bytes: 12 * 1024,
        max_peak_bytes: 17 * 1024,
    };
    let file = Hdf5File::from_bytes_with_options(&h5, hdf5_open_options()).unwrap();
    let cmi_ds = file.dataset("CMI").unwrap();
    let dqf_ds = file.dataset("DQF").unwrap();
    let cmi_chunks = cmi_ds.chunks();
    let dqf_chunks = dqf_ds.chunks();
    let cmi_spec = RegionPlanSpec {
        chunks: cmi_chunks.as_deref(),
        chunk_index: dataset_chunk_index_profile(&file, &cmi_ds),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 2,
        is_full_dataset: true,
    };
    let dqf_spec = RegionPlanSpec {
        chunks: dqf_chunks.as_deref(),
        chunk_index: dataset_chunk_index_profile(&file, &dqf_ds),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: true,
    };
    let (_, compact_sched) = plan_goes_render_window_with_full_specs(
        cmi_spec,
        cmi_spec,
        Some(dqf_spec),
        Some(dqf_spec),
        false,
        ny,
        nx,
        0,
        ny,
        0,
        nx,
        2,
        compact_budget,
    )
    .unwrap();
    assert!(
        matches!(compact_sched, PairReadSchedule::CompactDqf { .. }),
        "expected CompactDqf schedule under 14 KiB budget, got {compact_sched:?}"
    );
    let (compact_png, compact_cov, _) =
        render_goes_frame_with_budget(&h5, bounds, "visible", 256, compact_budget).unwrap();
    assert_eq!(compact_cov, ref_cov);
    assert_eq!(decode_test_png(&compact_png), decode_test_png(&ref_png));

    let compact_alloc_err = with_test_dqf_bitmask_alloc_failure(|| {
        render_goes_frame_with_budget(&h5, bounds, "visible", 256, compact_budget)
    })
    .unwrap_err();
    assert!(
        compact_alloc_err.starts_with(DQF_ADMISSION_REFUSED_PREFIX),
        "expected DQF admission refusal prefix, got {compact_alloc_err:?}"
    );
    assert_eq!(
        compact_alloc_err,
        "GOES DQF quality mask admission refused: GOES decoded grid exceeded available memory"
    );

    // 2. `StreamedCmiRenderPlan` (`11 KiB` ceiling < `16,448` B `CompactDqf` minimum, so BOTH
    //    ordinary and `CompactDqf` planning fail while streamed CMI tiles fit in `9,472` B):
    let stream_budget = ReadBudget {
        parallel_total_bytes: 0,
        parallel_scratch_bytes: 0,
        serial_slice_peak_bytes: 4 * 1024,
        max_peak_bytes: 11 * 1024,
    };
    assert!(plan_goes_render_window_with_full_specs(
        cmi_spec,
        cmi_spec,
        Some(dqf_spec),
        Some(dqf_spec),
        false,
        ny,
        nx,
        0,
        ny,
        0,
        nx,
        2,
        stream_budget,
    )
    .is_err());
    let (stream_png, stream_cov, _) =
        render_goes_frame_with_budget(&h5, bounds, "visible", 256, stream_budget).unwrap();
    assert_eq!(stream_cov, ref_cov);
    assert_eq!(decode_test_png(&stream_png), decode_test_png(&ref_png));

    let stream_alloc_err = with_test_dqf_bitmask_alloc_failure(|| {
        render_goes_frame_with_budget(&h5, bounds, "visible", 256, stream_budget)
    })
    .unwrap_err();
    assert!(
        stream_alloc_err.starts_with(DQF_ADMISSION_REFUSED_PREFIX),
        "expected DQF admission refusal prefix, got {stream_alloc_err:?}"
    );
    assert_eq!(
        stream_alloc_err,
        "GOES DQF quality mask admission refused: GOES decoded grid exceeded available memory"
    );

    // 3. Depth-1 `BTreeV2` (`BTIN` root + `BTLF` leaves, type-11 filtered chunks) with `[SZIP,
    //    DEFLATE]` on `DQF` (`16` chunks of `16 x 16`): verifies `inspect_btree_v2_regions_2d`
    //    and `verify_btree_dataset_regions_for_render` end-to-end against `hdf5-reader` 0.13.0!
    let szip_deflate: &[(u16, &[u32])] = &[
        (
            hdf5_reader::messages::filter_pipeline::FILTER_SZIP,
            &[128 | 8, 16, 8, 16],
        ),
        (hdf5_reader::messages::filter_pipeline::FILTER_DEFLATE, &[6]),
    ];
    let h5_v2 = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: szip_deflate,
            chunks: pack_u8_btree_chunks(&dqf_vals, ny, nx, 16, 16, 255, |_, _, raw| {
                let szip_bytes = encode_szip_8bit_raw_blocks(&raw, 16, 16);
                let mut enc =
                    flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                std::io::Write::write_all(&mut enc, &szip_bytes).unwrap();
                (0, enc.finish().unwrap())
            }),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::BTreeV2),
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let parsed_v2 = Hdf5File::from_bytes_with_options(&h5_v2, hdf5_open_options()).unwrap();
    let v2_dqf_ds = parsed_v2.dataset("DQF").unwrap();
    assert_eq!(v2_dqf_ds.read_raw_bytes().unwrap(), dqf_vals);
    assert!(matches!(
        verify_btree_dataset_regions_for_render(&parsed_v2, &v2_dqf_ds, 1, 0, ny, 0, nx, ny, nx),
        Some((
            RegionFilterInspection::Verified(ChunkFilterScratch::BoundedBytes(_)),
            RegionFilterInspection::Verified(ChunkFilterScratch::BoundedBytes(_)),
            Some(ChunkIndexProfile::FullWalk {
                total_records: 16,
                ..
            }),
        ))
    ));
    let (v2_png, v2_cov, _) = render_goes_frame(&h5_v2, bounds, "visible", 256).unwrap();
    assert_eq!(v2_cov, ref_cov);
    assert_eq!(decode_test_png(&v2_png), decode_test_png(&ref_png));
}

#[test]
fn ordinary_schedule_admitted_dqf_read_errors_fail_closed() {
    use hdf5_reader::checksum::fletcher32;
    use hdf5_reader::messages::filter_pipeline::FILTER_FLETCHER32;

    let dummy_plan = ReadPlan::Serial {
        total_elems: 4,
        peak_bytes: 32,
        retained_index_bytes: 0,
    };

    // 1. Sequential (dqf_first = true): admitted DQF read error propagates immediately without
    //    reading CMI.
    let seq_dqf_first = PairReadSchedule::Sequential {
        cmi: dummy_plan.clone(),
        dqf: dummy_plan.clone(),
        dqf_first: true,
        dqf_window: DqfReadWindow::SameAsCmi,
    };
    let cmi_called = AtomicBool::new(false);
    let (res, mask) = execute_cmi_dqf_schedule(
        &seq_dqf_first,
        |_| {
            cmi_called.store(true, Ordering::SeqCst);
            Ok(vec![1_u16; 4])
        },
        |_, _| Err::<Vec<u8>, _>("fletcher32 checksum mismatch".into()),
    );
    assert!(!cmi_called.load(Ordering::SeqCst));
    assert_eq!(res.unwrap_err(), "fletcher32 checksum mismatch");
    assert!(mask.is_none());

    // 2. Sequential (dqf_first = false): CMI succeeds, then DQF read error propagates fail-closed.
    let seq_cmi_first = PairReadSchedule::Sequential {
        cmi: dummy_plan.clone(),
        dqf: dummy_plan.clone(),
        dqf_first: false,
        dqf_window: DqfReadWindow::FullGrid,
    };
    let (res, mask) = execute_cmi_dqf_schedule(
        &seq_cmi_first,
        |_| Ok(vec![1_u16; 4]),
        |_, _| Err::<Vec<u8>, _>("fletcher32 checksum mismatch".into()),
    );
    assert_eq!(res.unwrap_err(), "fletcher32 checksum mismatch");
    assert!(mask.is_none());

    // 3. Concurrent (worker spawned): CMI succeeds, worker DQF read error propagates fail-closed.
    let concurrent = PairReadSchedule::Concurrent {
        cmi: dummy_plan.clone(),
        dqf: dummy_plan.clone(),
    };
    let (res, mask) = execute_cmi_dqf_schedule(
        &concurrent,
        |_| Ok(vec![1_u16; 4]),
        |_, _| Err::<Vec<u8>, _>("fletcher32 checksum mismatch".into()),
    );
    assert_eq!(res.unwrap_err(), "fletcher32 checksum mismatch");
    assert!(mask.is_none());

    // 4. Concurrent (spawn limit exhausted -> single-worker serial fallback): DQF error propagates.
    let (res, mask) = with_test_spawn_limit(0, || {
        execute_cmi_dqf_schedule(
            &concurrent,
            |_| Ok(vec![1_u16; 4]),
            |_, _| Err::<Vec<u8>, _>("fletcher32 checksum mismatch".into()),
        )
    });
    assert_eq!(res.unwrap_err(), "fletcher32 checksum mismatch");
    assert!(mask.is_none());

    // 5. CmiOnly keeps rendering without DQF when inspection omitted unsupported/absent DQF.
    let cmi_only = PairReadSchedule::CmiOnly(dummy_plan);
    let (res, mask): (_, Option<Vec<u8>>) = execute_cmi_dqf_schedule(
        &cmi_only,
        |_| Ok(vec![7_u16; 4]),
        |_, _| unreachable!("CmiOnly must not invoke read_dqf"),
    );
    assert_eq!(res.unwrap(), vec![7_u16; 4]);
    assert!(mask.is_none());

    // 6. End-to-end HDF5 fixture: admitted Fletcher32 DQF with a corrupted chunk checksum must fail
    //    closed across ordinary schedules instead of emitting an unscreened frame.
    let ny = 64;
    let nx = 64;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_vals: Vec<i16> = (0..(ny * nx))
        .map(|i| 400 + ((i * 19 + 3) % 500) as i16)
        .collect();
    let dqf_rejected = vec![2_u8; ny * nx];
    let fletcher_pipeline: &[(u16, &[u32])] = &[(FILTER_FLETCHER32, &[])];
    let h5_bad_fletcher_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: fletcher_pipeline,
            chunks: pack_u8_btree_chunks(&dqf_rejected, ny, nx, 16, 16, 255, |cr, cc, raw| {
                let mut csum = fletcher32(&raw);
                if cr == 0 && cc == 0 {
                    csum ^= 0xffff_ffff;
                }
                let mut out = raw;
                out.extend_from_slice(&csum.to_be_bytes());
                (0, out)
            }),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let parsed =
        Hdf5File::from_bytes_with_options(&h5_bad_fletcher_dqf, hdf5_open_options()).unwrap();
    let cmi_ds = parsed.dataset("CMI").unwrap();
    let dqf_ds = parsed.dataset("DQF").unwrap();
    assert_eq!(
        inspect_dataset_region_with_tile_fallback(&parsed, &dqf_ds, 1, 0, ny, 0, nx),
        RegionFilterInspection::Verified(ChunkFilterScratch::SingleBuffer)
    );
    let cmi_chunks = cmi_ds.chunks();
    let dqf_chunks = dqf_ds.chunks();
    let cmi_spec = RegionPlanSpec {
        chunks: cmi_chunks.as_deref(),
        chunk_index: dataset_chunk_index_profile(&parsed, &cmi_ds),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 2,
        is_full_dataset: true,
    };
    let dqf_spec = RegionPlanSpec {
        chunks: dqf_chunks.as_deref(),
        chunk_index: dataset_chunk_index_profile(&parsed, &dqf_ds),
        chunk_filter_scratch: ChunkFilterScratch::SingleBuffer,
        elem_size: 1,
        is_full_dataset: true,
    };
    let (_, sched) = plan_goes_render_window_with_full_specs(
        cmi_spec,
        cmi_spec,
        Some(dqf_spec),
        Some(dqf_spec),
        false,
        ny,
        nx,
        0,
        ny,
        0,
        nx,
        4,
        ReadBudget::default_goes(),
    )
    .unwrap();
    assert!(
        matches!(
            sched,
            PairReadSchedule::Concurrent { .. } | PairReadSchedule::Sequential { .. }
        ),
        "expected ordinary Concurrent or Sequential schedule, got {sched:?}"
    );
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };
    assert!(render_goes_frame(&h5_bad_fletcher_dqf, bounds, "visible", 4096).is_err());
    assert!(render_goes_frame_owned(h5_bad_fletcher_dqf, bounds, "visible", 4096).is_err());
}

#[test]
fn fetch_selects_in_tolerance_runner_up_on_dqf_admission_refusal_without_mislabeling() {
    use hdf5_reader::messages::filter_pipeline::FILTER_SZIP;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::thread::{self, JoinHandle};

    struct TestHttpServer {
        base: String,
        requests: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl TestHttpServer {
        fn start<F>(handler: F) -> Self
        where
            F: Fn(&str) -> (u16, Vec<u8>) + Send + Sync + 'static,
        {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let requests = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let (req_log, stop_flag, handler) = (requests.clone(), stop.clone(), Arc::new(handler));
            let thread = thread::spawn(move || {
                let mut workers = Vec::new();
                for conn in listener.incoming() {
                    let mut stream = conn.unwrap();
                    if stop_flag.load(Ordering::SeqCst) {
                        break;
                    }
                    let (req_log, handler) = (req_log.clone(), handler.clone());
                    workers.push(thread::spawn(move || {
                        stream
                            .set_read_timeout(Some(Duration::from_secs(2)))
                            .unwrap();
                        let mut reader = BufReader::new(&stream);
                        let mut first_line = String::new();
                        reader.read_line(&mut first_line).unwrap();
                        let path = first_line.split_whitespace().nth(1).unwrap().to_owned();
                        loop {
                            let mut hdr = String::new();
                            if reader.read_line(&mut hdr).unwrap() == 0 || hdr == "\r\n" {
                                break;
                            }
                        }
                        req_log.lock().unwrap().push(path.clone());
                        let (status, body) = handler(&path);
                        let headers = format!(
                            "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(headers.as_bytes());
                        let _ = stream.write_all(&body);
                    }));
                }
                for worker in workers {
                    worker.join().unwrap();
                }
            });
            Self {
                base,
                requests,
                stop,
                thread: Some(thread),
            }
        }

        fn recorded_paths(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl Drop for TestHttpServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
            if let Some(handle) = self.thread.take() {
                handle.join().unwrap();
            }
        }
    }

    let ny = 64_usize;
    let nx = 64_usize;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let cmi_vals: Vec<i16> = (0..(ny * nx))
        .map(|i| 300 + ((i * 23 + 9) % 700) as i16)
        .collect();
    let dqf_alt: Vec<u8> = (0..(ny * nx))
        .map(|i| if (i % nx).is_multiple_of(2) { 0 } else { 2 })
        .collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };

    // Payload A: [SZIP, SZIP] DQF -> rejected with DQF_ADMISSION_REFUSED_PREFIX.
    let szip_twice: &[(u16, &[u32])] = &[
        (FILTER_SZIP, &[128 | 8, 16, 8, 16]),
        (FILTER_SZIP, &[128 | 8, 2, 8, 2]),
    ];
    let h5_dqf_refused = Arc::new(build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: szip_twice,
            chunks: pack_u8_btree_chunks(&dqf_alt, ny, nx, 16, 16, 255, |_, _, raw| {
                let inner = encode_szip_8bit_raw_blocks(&raw, 16, 16);
                let outer = encode_szip_8bit_raw_blocks(&inner, 2, 2);
                (0, outer)
            }),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    ));

    // Payload B: valid bounded DQF frame with alternating 0/2 columns.
    let h5_dqf_valid = Arc::new(build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Implicit {
            values: &cmi_vals,
            chunk_dims: (16, 16),
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: &[],
            chunks: pack_u8_btree_chunks(&dqf_alt, ny, nx, 16, 16, 255, |_, _, raw| (0, raw)),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    ));
    let (expected_png, expected_cov, expected_res) =
        render_goes_frame(&h5_dqf_valid, bounds, "visible", MAX_OUTPUT_PIXELS).unwrap();

    // Payload C: non-DQF error (active unknown CMI filter 32000).
    let unknown_filter: &[(u16, &[u32])] = &[(32_000, &[])];
    let h5_cmi_bad_filter = Arc::new(build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (16, 16),
            filters: unknown_filter,
            chunks: pack_u8_btree_chunks(&dqf_alt, ny, nx, 16, 16, 255, |_, _, raw| (0, raw)),
            use_single_chunk_layout: false,
            index_layout: None,
            fill: 255,
            scale: 0.005,
            offset: 0.0,
        }),
        None,
        -75.0,
    ));

    let _ = rustls::crypto::ring::default_provider().install_default();
    let test_client = SatelliteClient {
        client: Ok(Client::builder()
            .no_proxy()
            .user_agent("SHARPpy-Reimagined")
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap()),
    };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let requested = OffsetDateTime::parse(
        "2026-05-01T12:00:00Z",
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let now = requested + time::Duration::seconds(30);

    let key_for = |hhmm: &str| {
        format!(
            "ABI-L2-CMIPC/2026/121/{}/OR_ABI-L2-CMIPC-M6C02_G19_s2026121{hhmm}000_e2026121{hhmm}370_c2026121{hhmm}480.nc",
            &hhmm[..2]
        )
    };
    let xml_listing = |keys: &[(&str, usize)]| -> Vec<u8> {
        let mut body = String::from("<ListBucketResult>");
        for (key, size) in keys {
            body.push_str(&format!(
                "<Contents><Key>{key}</Key><Size>{size}</Size></Contents>"
            ));
        }
        body.push_str("</ListBucketResult>");
        body.into_bytes()
    };

    // 1. Nearest (12:00) refused on DQF -> selects in-tolerance runner-up (11:55, 5 min away) and
    //    labels valid_time & source_url from 11:55.
    let key_1200 = key_for("1200");
    let key_1155 = key_for("1155");
    let (k_1200, k_1155) = (key_1200.clone(), key_1155.clone());
    let (p_bad, p_good) = (h5_dqf_refused.clone(), h5_dqf_valid.clone());
    let server1 = TestHttpServer::start(move |path| {
        if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F11%2F") {
            (200, xml_listing(&[(&k_1155, p_good.len())]))
        } else if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F12%2F") {
            (200, xml_listing(&[(&k_1200, p_bad.len())]))
        } else if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F13%2F") {
            (200, xml_listing(&[]))
        } else if path == format!("/{k_1200}") {
            (200, (*p_bad).clone())
        } else if path == format!("/{k_1155}") {
            (200, (*p_good).clone())
        } else {
            (404, Vec::new())
        }
    });
    let frame = rt
        .block_on(test_client.fetch_with_base_url(
            requested,
            bounds,
            "G19",
            &server1.base,
            "visible",
            now,
        ))
        .unwrap();
    assert_eq!(frame.valid_time, "2026-05-01T11:55:00Z");
    assert_eq!(frame.source_url, format!("{}/{}", server1.base, key_1155));
    assert_eq!(frame.coverage_fraction, expected_cov);
    assert_eq!(frame.native_resolution_km, expected_res);
    assert_eq!(
        decode_test_png(&frame.png_bytes),
        decode_test_png(&expected_png)
    );

    // 2. Nearest (12:00) refused on DQF while only alternate (11:35, 25 min away) exceeds
    //    DEFAULT_TIME_TOLERANCE -> must fail with DQF_ADMISSION_REFUSED_PREFIX without fetching 11:35.
    let key_1135 = key_for("1135");
    let (k_1200, k_1135) = (key_1200.clone(), key_1135.clone());
    let (p_bad, p_good) = (h5_dqf_refused.clone(), h5_dqf_valid.clone());
    let server2 = TestHttpServer::start(move |path| {
        if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F11%2F") {
            (200, xml_listing(&[(&k_1135, p_good.len())]))
        } else if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F12%2F") {
            (200, xml_listing(&[(&k_1200, p_bad.len())]))
        } else if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F13%2F") {
            (200, xml_listing(&[]))
        } else if path == format!("/{k_1200}") {
            (200, (*p_bad).clone())
        } else if path == format!("/{k_1135}") {
            (200, (*p_good).clone())
        } else {
            (404, Vec::new())
        }
    });
    let err_tol = match rt.block_on(test_client.fetch_with_base_url(
        requested,
        bounds,
        "G19",
        &server2.base,
        "visible",
        now,
    )) {
        Ok(_) => panic!("expected out-of-tolerance fallback refusal"),
        Err(err) => err,
    };
    assert!(
        err_tol.starts_with(DQF_ADMISSION_REFUSED_PREFIX),
        "expected DQF admission refusal prefix, got {err_tol:?}"
    );
    assert!(
        !server2
            .recorded_paths()
            .iter()
            .any(|p| p == &format!("/{key_1135}")),
        "out-of-tolerance candidate {key_1135} must not be downloaded"
    );

    // 3. Nearest (12:00) fails with non-DQF error -> must NOT fall back to 11:55 runner-up.
    let (k_1200, k_1155) = (key_1200.clone(), key_1155.clone());
    let (p_cmi_bad, p_good) = (h5_cmi_bad_filter.clone(), h5_dqf_valid.clone());
    let server3 = TestHttpServer::start(move |path| {
        if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F11%2F") {
            (200, xml_listing(&[(&k_1155, p_good.len())]))
        } else if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F12%2F") {
            (200, xml_listing(&[(&k_1200, p_cmi_bad.len())]))
        } else if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F13%2F") {
            (200, xml_listing(&[]))
        } else if path == format!("/{k_1200}") {
            (200, (*p_cmi_bad).clone())
        } else if path == format!("/{k_1155}") {
            (200, (*p_good).clone())
        } else {
            (404, Vec::new())
        }
    });
    let err_non_dqf = match rt.block_on(test_client.fetch_with_base_url(
        requested,
        bounds,
        "G19",
        &server3.base,
        "visible",
        now,
    )) {
        Ok(_) => panic!("expected non-DQF error without runner-up substitution"),
        Err(err) => err,
    };
    assert!(!err_non_dqf.starts_with(DQF_ADMISSION_REFUSED_PREFIX));
    assert!(
        !server3
            .recorded_paths()
            .iter()
            .any(|p| p == &format!("/{key_1155}")),
        "non-DQF failure must not download runner-up {key_1155}"
    );

    // 4. Replacement fallback is bounded to MAX_DQF_REFUSAL_CANDIDATE_ATTEMPTS (3): when
    //    12:00, 11:55, and 11:50 all refuse DQF, a 4th in-tolerance scan (11:45) is not fetched.
    let key_1150 = key_for("1150");
    let key_1145 = key_for("1145");
    let (k_1200, k_1155, k_1150, k_1145) = (key_1200, key_1155, key_1150, key_1145.clone());
    let (p_bad, p_good) = (h5_dqf_refused, h5_dqf_valid);
    let server4 = TestHttpServer::start(move |path| {
        if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F11%2F") {
            (
                200,
                xml_listing(&[
                    (&k_1145, p_good.len()),
                    (&k_1150, p_bad.len()),
                    (&k_1155, p_bad.len()),
                ]),
            )
        } else if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F12%2F") {
            (200, xml_listing(&[(&k_1200, p_bad.len())]))
        } else if path.contains("prefix=ABI-L2-CMIPC%2F2026%2F121%2F13%2F") {
            (200, xml_listing(&[]))
        } else if path == format!("/{k_1200}")
            || path == format!("/{k_1155}")
            || path == format!("/{k_1150}")
        {
            (200, (*p_bad).clone())
        } else if path == format!("/{k_1145}") {
            (200, (*p_good).clone())
        } else {
            (404, Vec::new())
        }
    });
    let err_cap = match rt.block_on(test_client.fetch_with_base_url(
        requested,
        bounds,
        "G19",
        &server4.base,
        "visible",
        now,
    )) {
        Ok(_) => panic!("expected attempt-cap refusal"),
        Err(err) => err,
    };
    assert!(
        err_cap.starts_with(DQF_ADMISSION_REFUSED_PREFIX),
        "expected DQF admission refusal prefix, got {err_cap:?}"
    );
    assert!(
        !server4
            .recorded_paths()
            .iter()
            .any(|p| p == &format!("/{key_1145}")),
        "4th scan {key_1145} beyond attempt cap must not be downloaded"
    );
}

#[derive(Clone, Default)]
enum EdgeAxisIndex {
    #[default]
    Auto,
    BTreeV1,
    FixedArray {
        extra_trailing_chunk: Option<(Vec<u8>, u64)>,
    },
    ExtensibleArray,
    BTreeV2,
}

struct EdgeAxisSpec {
    len: usize,
    dtype: Vec<u8>,
    payload: Vec<u8>,
    filters: Vec<(u16, Vec<u32>)>,
    unallocated_contiguous: bool,
    index: EdgeAxisIndex,
    declared_filtered_size: Option<u64>,
}

struct EdgeCmiSpec {
    dtype: Vec<u8>,
    fill_raw: Vec<u8>,
    unsigned_attr: bool,
    scale: f64,
    offset: f64,
    payload: Vec<u8>,
}

fn build_edge_case_goes_hdf5(x: EdgeAxisSpec, y: EdgeAxisSpec, cmi: EdgeCmiSpec) -> Vec<u8> {
    use hdf5_reader::checksum::jenkins_lookup3;
    use hdf5_reader::superblock::HDF5_MAGIC;

    let pad8 = |bytes: &[u8]| -> Vec<u8> {
        let mut out = bytes.to_vec();
        out.resize((bytes.len() + 7) & !7, 0);
        out
    };
    let ohdr_msg = |msg_type: u8, payload: &[u8]| -> Vec<u8> {
        let mut m = Vec::with_capacity(4 + payload.len());
        m.push(msg_type);
        m.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        m.push(0);
        m.extend_from_slice(payload);
        m
    };
    let build_ohdr = |msgs: &[Vec<u8>]| -> Vec<u8> {
        let body_len: usize = msgs.iter().map(Vec::len).sum();
        let mut out = Vec::with_capacity(10 + body_len + 4);
        out.extend_from_slice(b"OHDR");
        out.push(2);
        out.push(0x02);
        out.extend_from_slice(&(body_len as u32).to_le_bytes());
        for m in msgs {
            out.extend_from_slice(m);
        }
        let csum = jenkins_lookup3(&out);
        out.extend_from_slice(&csum.to_le_bytes());
        out
    };
    let ds_bytes = |dims: &[u64]| -> Vec<u8> {
        let mut b = vec![1, dims.len() as u8, 0, 0, 0, 0, 0, 0];
        for &d in dims {
            b.extend_from_slice(&d.to_le_bytes());
        }
        b
    };
    let dt_f64 = || -> Vec<u8> {
        let mut b = Vec::with_capacity(20);
        b.extend_from_slice(&(1_u32 | (1 << 4) | (0x20 << 8)).to_le_bytes());
        b.extend_from_slice(&8_u32.to_le_bytes());
        b.extend_from_slice(&0_u16.to_le_bytes());
        b.extend_from_slice(&64_u16.to_le_bytes());
        b.extend_from_slice(&[52, 11, 0, 52]);
        b.extend_from_slice(&1023_u32.to_le_bytes());
        b
    };
    let dt_int = |size: u8, signed: bool| -> Vec<u8> {
        let mut b = Vec::with_capacity(12);
        let flags = if signed { 0x08_u32 } else { 0 };
        b.extend_from_slice(&((1 << 4) | (flags << 8)).to_le_bytes());
        b.extend_from_slice(&(size as u32).to_le_bytes());
        b.extend_from_slice(&0_u16.to_le_bytes());
        b.extend_from_slice(&((size as u16) * 8).to_le_bytes());
        b
    };
    let dt_str = |len: usize| -> Vec<u8> {
        let mut b = Vec::with_capacity(8);
        b.extend_from_slice(&(3_u32 | (1 << 4)).to_le_bytes());
        b.extend_from_slice(&(len as u32).to_le_bytes());
        b
    };
    let attr_msg = |name: &str, dt: &[u8], raw_val: &[u8]| -> Vec<u8> {
        let ds = ds_bytes(&[]);
        let mut p = Vec::new();
        p.push(1);
        p.push(0);
        p.extend_from_slice(&(name.len() as u16).to_le_bytes());
        p.extend_from_slice(&(dt.len() as u16).to_le_bytes());
        p.extend_from_slice(&(ds.len() as u16).to_le_bytes());
        p.extend_from_slice(&pad8(name.as_bytes()));
        p.extend_from_slice(&pad8(dt));
        p.extend_from_slice(&pad8(&ds));
        p.extend_from_slice(raw_val);
        ohdr_msg(0x0C, &p)
    };
    let link_msg = |name: &str, addr: u64| -> Vec<u8> {
        let mut p = Vec::with_capacity(3 + name.len() + 8);
        p.push(1);
        p.push(0);
        p.push(name.len() as u8);
        p.extend_from_slice(name.as_bytes());
        p.extend_from_slice(&addr.to_le_bytes());
        ohdr_msg(0x06, &p)
    };
    let layout_contig = |addr: u64, size: usize| -> Vec<u8> {
        let mut p = vec![4, 1];
        p.extend_from_slice(&addr.to_le_bytes());
        p.extend_from_slice(&(size as u64).to_le_bytes());
        ohdr_msg(0x08, &p)
    };
    let filter_pipeline_msg = |filters: &[(u16, Vec<u32>)]| -> Vec<u8> {
        let mut p = vec![2_u8, filters.len() as u8];
        for (id, cd) in filters {
            p.extend_from_slice(&id.to_le_bytes());
            if *id >= 256 {
                p.extend_from_slice(&0_u16.to_le_bytes());
            }
            p.extend_from_slice(&1_u16.to_le_bytes());
            p.extend_from_slice(&(cd.len() as u16).to_le_bytes());
            for &val in cd {
                p.extend_from_slice(&val.to_le_bytes());
            }
        }
        ohdr_msg(0x0B, &p)
    };

    let mut file = vec![0_u8; 48];
    let push_blob = |buf: &mut Vec<u8>, bytes: &[u8]| -> u64 {
        buf.resize((buf.len() + 7) & !7, 0);
        let addr = buf.len() as u64;
        buf.extend_from_slice(bytes);
        addr
    };

    let build_axis_ohdr = |buf: &mut Vec<u8>, spec: &EdgeAxisSpec| -> u64 {
        let mut msgs = vec![
            ohdr_msg(0x01, &ds_bytes(&[spec.len as u64])),
            ohdr_msg(0x03, &spec.dtype),
        ];
        if spec.unallocated_contiguous {
            msgs.push(layout_contig(u64::MAX, 0));
        } else {
            let stored_len = spec
                .declared_filtered_size
                .unwrap_or(spec.payload.len() as u64);
            match &spec.index {
                EdgeAxisIndex::BTreeV1 => {
                    let chunk_addr = push_blob(buf, &spec.payload);
                    let elem_size = u32::from_le_bytes(spec.dtype[4..8].try_into().unwrap());
                    let mut tree = Vec::with_capacity(8 + 16 + 24 + 8 + 24);
                    tree.extend_from_slice(b"TREE");
                    tree.push(1);
                    tree.push(0);
                    tree.extend_from_slice(&1_u16.to_le_bytes());
                    tree.extend_from_slice(&u64::MAX.to_le_bytes());
                    tree.extend_from_slice(&u64::MAX.to_le_bytes());
                    tree.extend_from_slice(&(stored_len as u32).to_le_bytes());
                    tree.extend_from_slice(&0_u32.to_le_bytes());
                    tree.extend_from_slice(&0_u64.to_le_bytes());
                    tree.extend_from_slice(&0_u64.to_le_bytes());
                    tree.extend_from_slice(&chunk_addr.to_le_bytes());
                    tree.extend_from_slice(&[0_u8; 24]);
                    let tree_addr = push_blob(buf, &tree);

                    let mut p = vec![3, 2, 2];
                    p.extend_from_slice(&tree_addr.to_le_bytes());
                    p.extend_from_slice(&(spec.len as u32).to_le_bytes());
                    p.extend_from_slice(&elem_size.to_le_bytes());
                    msgs.push(ohdr_msg(0x08, &p));
                    if !spec.filters.is_empty() {
                        msgs.push(filter_pipeline_msg(&spec.filters));
                    }
                }
                EdgeAxisIndex::FixedArray {
                    extra_trailing_chunk,
                } => {
                    let is_filtered = !spec.filters.is_empty();
                    let entry_size: u8 = if is_filtered { 16 } else { 8 };
                    let client_id: u8 = u8::from(is_filtered);
                    let entries = if let Some((extra_payload, extra_sz)) = extra_trailing_chunk {
                        let extra_addr = push_blob(buf, extra_payload);
                        vec![
                            (u64::MAX, 0_u32, 0_u32),
                            (extra_addr, *extra_sz as u32, 0_u32),
                        ]
                    } else {
                        let chunk_addr = push_blob(buf, &spec.payload);
                        vec![(chunk_addr, stored_len as u32, 0_u32)]
                    };
                    let fahd_addr = push_blob(buf, &[0_u8; 28]);
                    let mut fadb = Vec::new();
                    fadb.extend_from_slice(b"FADB");
                    fadb.push(0);
                    fadb.push(client_id);
                    fadb.extend_from_slice(&fahd_addr.to_le_bytes());
                    for (addr, sz, mask) in &entries {
                        fadb.extend_from_slice(&addr.to_le_bytes());
                        if is_filtered {
                            fadb.extend_from_slice(&sz.to_le_bytes());
                            fadb.extend_from_slice(&mask.to_le_bytes());
                        }
                    }
                    let fadb_csum = jenkins_lookup3(&fadb);
                    fadb.extend_from_slice(&fadb_csum.to_le_bytes());
                    let fadb_addr = push_blob(buf, &fadb);

                    let mut fahd = Vec::with_capacity(28);
                    fahd.extend_from_slice(b"FAHD");
                    fahd.push(0);
                    fahd.push(client_id);
                    fahd.push(entry_size);
                    fahd.push(0);
                    fahd.extend_from_slice(&(entries.len() as u64).to_le_bytes());
                    fahd.extend_from_slice(&fadb_addr.to_le_bytes());
                    let fahd_csum = jenkins_lookup3(&fahd);
                    fahd.extend_from_slice(&fahd_csum.to_le_bytes());
                    let fahd_off = fahd_addr as usize;
                    buf[fahd_off..fahd_off + 28].copy_from_slice(&fahd);

                    let mut p = vec![4, 2, 0, 1, 4];
                    p.extend_from_slice(&(spec.len as u32).to_le_bytes());
                    p.push(3);
                    p.push(0);
                    p.extend_from_slice(&fahd_addr.to_le_bytes());
                    msgs.push(ohdr_msg(0x08, &p));
                    if is_filtered {
                        msgs.push(filter_pipeline_msg(&spec.filters));
                    }
                }
                EdgeAxisIndex::ExtensibleArray => {
                    let is_filtered = !spec.filters.is_empty();
                    let entry_size: u8 = if is_filtered { 16 } else { 8 };
                    let client_id: u8 = u8::from(is_filtered);
                    let chunk_addr = push_blob(buf, &spec.payload);
                    let eahd_len = 12 + 6 * 8 + 8 + 4;
                    let eahd_addr = push_blob(buf, &vec![0_u8; eahd_len]);

                    let mut eaib = Vec::new();
                    eaib.extend_from_slice(b"EAIB");
                    eaib.push(0);
                    eaib.push(client_id);
                    eaib.extend_from_slice(&eahd_addr.to_le_bytes());
                    eaib.extend_from_slice(&chunk_addr.to_le_bytes());
                    if is_filtered {
                        eaib.extend_from_slice(&(stored_len as u32).to_le_bytes());
                        eaib.extend_from_slice(&0_u32.to_le_bytes());
                    }
                    for _ in 0..4 {
                        eaib.extend_from_slice(&u64::MAX.to_le_bytes());
                    }
                    let eaib_csum = jenkins_lookup3(&eaib);
                    eaib.extend_from_slice(&eaib_csum.to_le_bytes());
                    let eaib_addr = push_blob(buf, &eaib);

                    let mut eahd = Vec::with_capacity(eahd_len);
                    eahd.extend_from_slice(b"EAHD");
                    eahd.push(0);
                    eahd.push(client_id);
                    eahd.push(entry_size);
                    eahd.push(4);
                    eahd.push(1);
                    eahd.push(2);
                    eahd.push(2);
                    eahd.push(2);
                    for stat in [0_u64, 0, 0, 0, 0, 1] {
                        eahd.extend_from_slice(&stat.to_le_bytes());
                    }
                    eahd.extend_from_slice(&eaib_addr.to_le_bytes());
                    let eahd_csum = jenkins_lookup3(&eahd);
                    eahd.extend_from_slice(&eahd_csum.to_le_bytes());
                    let eahd_off = eahd_addr as usize;
                    buf[eahd_off..eahd_off + eahd_len].copy_from_slice(&eahd);

                    let mut p = vec![4, 2, 0, 1, 4];
                    p.extend_from_slice(&(spec.len as u32).to_le_bytes());
                    p.extend_from_slice(&[4, 4, 1, 2, 2, 2]);
                    p.extend_from_slice(&eahd_addr.to_le_bytes());
                    msgs.push(ohdr_msg(0x08, &p));
                    if is_filtered {
                        msgs.push(filter_pipeline_msg(&spec.filters));
                    }
                }
                EdgeAxisIndex::BTreeV2 => {
                    let is_filtered = !spec.filters.is_empty();
                    let btree_type: u8 = if is_filtered { 11 } else { 10 };
                    let record_size: usize = if is_filtered { 24 } else { 16 };
                    let node_size: usize = 512;
                    let chunk_addr = push_blob(buf, &spec.payload);

                    let mut btlf = Vec::with_capacity(node_size);
                    btlf.extend_from_slice(b"BTLF");
                    btlf.push(0);
                    btlf.push(btree_type);
                    btlf.extend_from_slice(&chunk_addr.to_le_bytes());
                    if is_filtered {
                        btlf.extend_from_slice(&(stored_len as u32).to_le_bytes());
                        btlf.extend_from_slice(&0_u32.to_le_bytes());
                    }
                    btlf.extend_from_slice(&0_u64.to_le_bytes());
                    let btlf_csum = jenkins_lookup3(&btlf);
                    btlf.extend_from_slice(&btlf_csum.to_le_bytes());
                    btlf.resize(node_size, 0);
                    let btlf_addr = push_blob(buf, &btlf);

                    let mut bthd = Vec::with_capacity(38);
                    bthd.extend_from_slice(b"BTHD");
                    bthd.push(0);
                    bthd.push(btree_type);
                    bthd.extend_from_slice(&(node_size as u32).to_le_bytes());
                    bthd.extend_from_slice(&(record_size as u16).to_le_bytes());
                    bthd.extend_from_slice(&0_u16.to_le_bytes());
                    bthd.push(100);
                    bthd.push(40);
                    bthd.extend_from_slice(&btlf_addr.to_le_bytes());
                    bthd.extend_from_slice(&1_u16.to_le_bytes());
                    bthd.extend_from_slice(&1_u64.to_le_bytes());
                    let bthd_csum = jenkins_lookup3(&bthd);
                    bthd.extend_from_slice(&bthd_csum.to_le_bytes());
                    let bthd_addr = push_blob(buf, &bthd);

                    let mut p = vec![4, 2, 0, 1, 4];
                    p.extend_from_slice(&(spec.len as u32).to_le_bytes());
                    p.push(5);
                    p.extend_from_slice(&[0_u8; 6]);
                    p.extend_from_slice(&bthd_addr.to_le_bytes());
                    msgs.push(ohdr_msg(0x08, &p));
                    if is_filtered {
                        msgs.push(filter_pipeline_msg(&spec.filters));
                    }
                }
                EdgeAxisIndex::Auto if !spec.filters.is_empty() => {
                    let chunk_addr = push_blob(buf, &spec.payload);
                    let mut p = vec![4, 2, 0x02, 1, 4];
                    p.extend_from_slice(&(spec.len as u32).to_le_bytes());
                    p.push(1);
                    p.extend_from_slice(&stored_len.to_le_bytes());
                    p.extend_from_slice(&0_u32.to_le_bytes());
                    p.extend_from_slice(&chunk_addr.to_le_bytes());
                    msgs.push(ohdr_msg(0x08, &p));
                    msgs.push(filter_pipeline_msg(&spec.filters));
                }
                EdgeAxisIndex::Auto => {
                    let addr = push_blob(buf, &spec.payload);
                    msgs.push(layout_contig(addr, spec.payload.len()));
                }
            }
        }
        let ohdr = build_ohdr(&msgs);
        push_blob(buf, &ohdr)
    };

    let f64_dt = dt_f64();
    let x_addr = build_axis_ohdr(&mut file, &x);
    let y_addr = build_axis_ohdr(&mut file, &y);

    let proj_data_addr = push_blob(&mut file, &0_i32.to_le_bytes());
    let proj_ohdr = build_ohdr(&[
        ohdr_msg(0x01, &ds_bytes(&[])),
        ohdr_msg(0x03, &dt_int(4, true)),
        layout_contig(proj_data_addr, 4),
        attr_msg(
            "perspective_point_height",
            &f64_dt,
            &35_786_023.0_f64.to_le_bytes(),
        ),
        attr_msg(
            "longitude_of_projection_origin",
            &f64_dt,
            &(-75.0_f64).to_le_bytes(),
        ),
        attr_msg("sweep_angle_axis", &dt_str(1), b"x"),
        attr_msg("semi_major_axis", &f64_dt, &6_378_137.0_f64.to_le_bytes()),
        attr_msg(
            "semi_minor_axis",
            &f64_dt,
            &6_356_752.314_14_f64.to_le_bytes(),
        ),
    ]);
    let proj_addr = push_blob(&mut file, &proj_ohdr);

    let cmi_layout = if cmi.payload.is_empty() {
        layout_contig(u64::MAX, 0)
    } else {
        let addr = push_blob(&mut file, &cmi.payload);
        layout_contig(addr, cmi.payload.len())
    };
    let mut cmi_msgs = vec![
        ohdr_msg(0x01, &ds_bytes(&[y.len as u64, x.len as u64])),
        ohdr_msg(0x03, &cmi.dtype),
        cmi_layout,
        attr_msg("_FillValue", &cmi.dtype, &cmi.fill_raw),
        attr_msg("scale_factor", &f64_dt, &cmi.scale.to_le_bytes()),
        attr_msg("add_offset", &f64_dt, &cmi.offset.to_le_bytes()),
    ];
    if cmi.unsigned_attr {
        cmi_msgs.push(attr_msg("_Unsigned", &dt_str(4), b"true"));
    }
    let cmi_ohdr = build_ohdr(&cmi_msgs);
    let cmi_addr = push_blob(&mut file, &cmi_ohdr);

    let root_ohdr = build_ohdr(&[
        link_msg("x", x_addr),
        link_msg("y", y_addr),
        link_msg("goes_imager_projection", proj_addr),
        link_msg("CMI", cmi_addr),
    ]);
    let root_addr = push_blob(&mut file, &root_ohdr);

    let total_len = file.len() as u64;
    let mut sb = Vec::with_capacity(48);
    sb.extend_from_slice(&HDF5_MAGIC);
    sb.extend_from_slice(&[2, 8, 8, 0]);
    sb.extend_from_slice(&0_u64.to_le_bytes());
    sb.extend_from_slice(&u64::MAX.to_le_bytes());
    sb.extend_from_slice(&total_len.to_le_bytes());
    sb.extend_from_slice(&root_addr.to_le_bytes());
    let sb_csum = jenkins_lookup3(&sb);
    sb.extend_from_slice(&sb_csum.to_le_bytes());
    file[..48].copy_from_slice(&sb);
    file
}

fn test_f64_dt_le() -> Vec<u8> {
    let mut b = Vec::with_capacity(20);
    b.extend_from_slice(&(1_u32 | (1 << 4) | (0x20 << 8)).to_le_bytes());
    b.extend_from_slice(&8_u32.to_le_bytes());
    b.extend_from_slice(&0_u16.to_le_bytes());
    b.extend_from_slice(&64_u16.to_le_bytes());
    b.extend_from_slice(&[52, 11, 0, 52]);
    b.extend_from_slice(&1023_u32.to_le_bytes());
    b
}

fn test_int_dt_le(size: u8, signed: bool) -> Vec<u8> {
    let mut b = Vec::with_capacity(12);
    let flags = if signed { 0x08_u32 } else { 0 };
    b.extend_from_slice(&((1 << 4) | (flags << 8)).to_le_bytes());
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&0_u16.to_le_bytes());
    b.extend_from_slice(&((size as u16) * 8).to_le_bytes());
    b
}

#[test]
fn unsigned_cmi_fill_value_renders_transparent_without_dqf() {
    let ny = 32_usize;
    let nx = 32_usize;
    let x_raw: Vec<u8> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .flat_map(f64::to_le_bytes)
        .collect();
    let y_raw: Vec<u8> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .flat_map(f64::to_le_bytes)
        .collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };

    // Signed i16 storage with `_Unsigned = "true"` and `_FillValue = -1_i16` (unsigned 65535).
    let mut i16_bytes = Vec::with_capacity(ny * nx * 2);
    for _r in 0..ny {
        for c in 0..nx {
            let v: i16 = if c < nx / 2 { -1 } else { 500 };
            i16_bytes.extend_from_slice(&v.to_le_bytes());
        }
    }
    let h5_i16 = build_edge_case_goes_hdf5(
        EdgeAxisSpec {
            len: nx,
            dtype: test_f64_dt_le(),
            payload: x_raw.clone(),
            filters: Vec::new(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeAxisSpec {
            len: ny,
            dtype: test_f64_dt_le(),
            payload: y_raw.clone(),
            filters: Vec::new(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeCmiSpec {
            dtype: test_int_dt_le(2, true),
            fill_raw: (-1_i16).to_le_bytes().to_vec(),
            unsigned_attr: true,
            scale: 0.001,
            offset: 0.0,
            payload: i16_bytes,
        },
    );
    let (png_i16, cov_i16, _) = render_goes_frame(&h5_i16, bounds, "visible", 256).unwrap();
    let owned_i16 = render_goes_frame_owned(h5_i16, bounds, "visible", 256).unwrap();
    assert_eq!(png_i16, owned_i16.0);
    assert!(
        cov_i16 > 0.2 && cov_i16 < 0.8,
        "unexpected coverage {cov_i16}"
    );
    let ((w, h, color, _), gray_alpha) = decode_test_png(&png_i16);
    assert_eq!(color, png::ColorType::GrayscaleAlpha);
    assert!(w > 0 && h > 0);
    assert!(gray_alpha.as_chunks::<2>().0.iter().any(|px| px[1] == 0));
    assert!(gray_alpha.as_chunks::<2>().0.iter().any(|px| px[1] > 0));

    // Signed i8 storage with `_Unsigned = "true"` and `_FillValue = -1_i8` (unsigned 255).
    let mut i8_bytes = Vec::with_capacity(ny * nx);
    for _r in 0..ny {
        for c in 0..nx {
            i8_bytes.push(if c < nx / 2 { -1_i8 as u8 } else { 100 });
        }
    }
    let h5_i8 = build_edge_case_goes_hdf5(
        EdgeAxisSpec {
            len: nx,
            dtype: test_f64_dt_le(),
            payload: x_raw,
            filters: Vec::new(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeAxisSpec {
            len: ny,
            dtype: test_f64_dt_le(),
            payload: y_raw,
            filters: Vec::new(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeCmiSpec {
            dtype: test_int_dt_le(1, true),
            fill_raw: vec![-1_i8 as u8],
            unsigned_attr: true,
            scale: 0.005,
            offset: 0.0,
            payload: i8_bytes,
        },
    );
    let (png_i8, cov_i8, _) = render_goes_frame(&h5_i8, bounds, "visible", 256).unwrap();
    assert!(
        cov_i8 > 0.2 && cov_i8 < 0.8,
        "unexpected i8 coverage {cov_i8}"
    );
    let (_, gray_alpha_i8) = decode_test_png(&png_i8);
    assert!(gray_alpha_i8.as_chunks::<2>().0.iter().any(|px| px[1] == 0));
    assert!(gray_alpha_i8.as_chunks::<2>().0.iter().any(|px| px[1] > 0));
}

#[test]
fn unallocated_giant_contiguous_axis_rejected_before_allocation() {
    let giant_len = super::decode::MAX_AXIS_LEN + 1;
    let h5 = build_edge_case_goes_hdf5(
        EdgeAxisSpec {
            len: giant_len,
            dtype: test_int_dt_le(1, false),
            payload: Vec::new(),
            filters: Vec::new(),
            unallocated_contiguous: true,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeAxisSpec {
            len: giant_len,
            dtype: test_int_dt_le(1, false),
            payload: Vec::new(),
            filters: Vec::new(),
            unallocated_contiguous: true,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeCmiSpec {
            dtype: test_int_dt_le(2, true),
            fill_raw: (-1_i16).to_le_bytes().to_vec(),
            unsigned_attr: true,
            scale: 0.001,
            offset: 0.0,
            payload: Vec::new(),
        },
    );
    assert!(h5.len() < 4096);
    let err = render_goes_frame(
        &h5,
        Bounds {
            west: -78.0,
            east: -72.0,
            south: 30.0,
            north: 40.0,
        },
        "visible",
        256,
    )
    .unwrap_err();
    assert!(
        err.contains("GOES fixed-grid coordinate axis exceeds safety limit"),
        "unexpected error: {err}"
    );
}

#[test]
fn chunked_1d_axis_with_szip_deflate_chain_rejected_before_read() {
    use hdf5_reader::messages::filter_pipeline::{FILTER_DEFLATE, FILTER_NBIT, FILTER_SZIP};
    let n = 16_usize;
    let y_raw: Vec<u8> = (0..n)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((n - 1) as f64))
        .flat_map(f64::to_le_bytes)
        .collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };

    // Unbounded SZIP -> NBIT chain on a 4-byte SingleChunk must fail before reading/decoding.
    let h5_unbounded = build_edge_case_goes_hdf5(
        EdgeAxisSpec {
            len: n,
            dtype: test_int_dt_le(1, false),
            payload: vec![0_u8; 4],
            filters: vec![
                (FILTER_SZIP, vec![128 | 8, 16, 8, 16]),
                (FILTER_NBIT, vec![]),
            ],
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeAxisSpec {
            len: n,
            dtype: test_f64_dt_le(),
            payload: y_raw.clone(),
            filters: Vec::new(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeCmiSpec {
            dtype: test_int_dt_le(2, true),
            fill_raw: 32767_i16.to_le_bytes().to_vec(),
            unsigned_attr: false,
            scale: 0.001,
            offset: 0.0,
            payload: vec![0_u8; n * n * 2],
        },
    );
    let err_unbounded = render_goes_frame(&h5_unbounded, bounds, "visible", 256).unwrap_err();
    assert!(
        err_unbounded
            .contains("GOES fixed-grid coordinate axis filter pipeline exceeds safety limit"),
        "unexpected unbounded chain error: {err_unbounded}"
    );

    // Bounded SZIP -> DEFLATE chain whose 16 KiB compressed chunk can inflate past 16 MiB must fail.
    let h5_large_deflate = build_edge_case_goes_hdf5(
        EdgeAxisSpec {
            len: n,
            dtype: test_int_dt_le(1, false),
            payload: vec![0_u8; 16 * 1024],
            filters: vec![
                (FILTER_SZIP, vec![128 | 8, 16, 8, 16]),
                (FILTER_DEFLATE, vec![6]),
            ],
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeAxisSpec {
            len: n,
            dtype: test_f64_dt_le(),
            payload: y_raw,
            filters: Vec::new(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeCmiSpec {
            dtype: test_int_dt_le(2, true),
            fill_raw: 32767_i16.to_le_bytes().to_vec(),
            unsigned_attr: false,
            scale: 0.001,
            offset: 0.0,
            payload: vec![0_u8; n * n * 2],
        },
    );
    let err_large = render_goes_frame(&h5_large_deflate, bounds, "visible", 256).unwrap_err();
    assert!(
        err_large.contains("GOES fixed-grid coordinate axis filter exceeds safety limit"),
        "unexpected SZIP+DEFLATE error: {err_large}"
    );
}

#[test]
fn large_goes_file_with_shuffled_1d_axes_renders_cleanly() {
    use flate2::{write::ZlibEncoder, Compression};
    use hdf5_reader::checksum::jenkins_lookup3;
    use hdf5_reader::messages::filter_pipeline::{FILTER_DEFLATE, FILTER_SHUFFLE};
    use std::io::Write;

    let shuffle_and_deflate = |raw: &[u8], elem_size: usize| -> Vec<u8> {
        let n_elems = raw.len() / elem_size;
        let mut shuffled = vec![0_u8; raw.len()];
        for byte_idx in 0..elem_size {
            let dst = byte_idx * n_elems;
            for elem in 0..n_elems {
                shuffled[dst + elem] = raw[elem * elem_size + byte_idx];
            }
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&shuffled).unwrap();
        encoder.finish().unwrap()
    };
    let pad_hdf5_eof = |h5: &mut Vec<u8>, target_len: usize| {
        if h5.len() < target_len {
            h5.resize(target_len, 0);
            let eof = h5.len() as u64;
            h5[28..36].copy_from_slice(&eof.to_le_bytes());
            let csum = jenkins_lookup3(&h5[..44]);
            h5[44..48].copy_from_slice(&csum.to_le_bytes());
        }
    };

    let ny = 32_usize;
    let nx = 32_usize;
    let x_raw: Vec<u8> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .flat_map(f64::to_le_bytes)
        .collect();
    let y_raw: Vec<u8> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .flat_map(f64::to_le_bytes)
        .collect();
    let x_z = shuffle_and_deflate(&x_raw, 8);
    let y_z = shuffle_and_deflate(&y_raw, 8);
    let filters = vec![(FILTER_SHUFFLE, vec![8]), (FILTER_DEFLATE, vec![6])];
    let cmi_payload: Vec<u8> = (0..ny * nx).flat_map(|_| 500_i16.to_le_bytes()).collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };

    let mut h5_single = build_edge_case_goes_hdf5(
        EdgeAxisSpec {
            len: nx,
            dtype: test_f64_dt_le(),
            payload: x_z.clone(),
            filters: filters.clone(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeAxisSpec {
            len: ny,
            dtype: test_f64_dt_le(),
            payload: y_z.clone(),
            filters: filters.clone(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeCmiSpec {
            dtype: test_int_dt_le(2, false),
            fill_raw: u16::MAX.to_le_bytes().to_vec(),
            unsigned_attr: false,
            scale: 0.001,
            offset: 0.0,
            payload: cmi_payload.clone(),
        },
    );
    pad_hdf5_eof(&mut h5_single, 17 * 1024 * 1024 + 64);
    assert!(h5_single.len() > 16 * 1024 * 1024);
    let (png_single, cov_single, _) =
        render_goes_frame(&h5_single, bounds, "visible", 256).unwrap();
    assert!(cov_single > 0.5, "unexpected coverage {cov_single}");

    let mut h5_btree = build_edge_case_goes_hdf5(
        EdgeAxisSpec {
            len: nx,
            dtype: test_f64_dt_le(),
            payload: x_z,
            filters: filters.clone(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::BTreeV1,
            declared_filtered_size: None,
        },
        EdgeAxisSpec {
            len: ny,
            dtype: test_f64_dt_le(),
            payload: y_z,
            filters,
            unallocated_contiguous: false,
            index: EdgeAxisIndex::BTreeV1,
            declared_filtered_size: None,
        },
        EdgeCmiSpec {
            dtype: test_int_dt_le(2, false),
            fill_raw: u16::MAX.to_le_bytes().to_vec(),
            unsigned_attr: false,
            scale: 0.001,
            offset: 0.0,
            payload: cmi_payload.clone(),
        },
    );
    pad_hdf5_eof(&mut h5_btree, 17 * 1024 * 1024 + 64);
    let (png_btree, cov_btree, _) = render_goes_frame(&h5_btree, bounds, "visible", 256).unwrap();
    assert_eq!(png_btree, png_single);
    assert!((cov_btree - cov_single).abs() < 1e-6);

    let mut h5_bad_shuffle = build_edge_case_goes_hdf5(
        EdgeAxisSpec {
            len: nx,
            dtype: test_f64_dt_le(),
            payload: vec![0_u8; 4],
            filters: vec![(FILTER_SHUFFLE, vec![8])],
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: Some((16 * 1024 * 1024 + 1) as u64),
        },
        EdgeAxisSpec {
            len: ny,
            dtype: test_f64_dt_le(),
            payload: y_raw,
            filters: Vec::new(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeCmiSpec {
            dtype: test_int_dt_le(2, false),
            fill_raw: u16::MAX.to_le_bytes().to_vec(),
            unsigned_attr: false,
            scale: 0.001,
            offset: 0.0,
            payload: cmi_payload,
        },
    );
    pad_hdf5_eof(&mut h5_bad_shuffle, 17 * 1024 * 1024 + 64);
    let err = render_goes_frame(&h5_bad_shuffle, bounds, "visible", 256).unwrap_err();
    assert!(
        err.contains("GOES fixed-grid coordinate axis filter exceeds safety limit"),
        "unexpected error for oversized shuffle chunk: {err}"
    );
}

#[test]
fn chunked_1d_axes_fixed_array_extensible_array_and_btree_v2_are_verified() {
    use flate2::{write::ZlibEncoder, Compression};
    use hdf5_reader::checksum::jenkins_lookup3;
    use hdf5_reader::messages::filter_pipeline::{
        FILTER_DEFLATE, FILTER_NBIT, FILTER_SHUFFLE, FILTER_SZIP,
    };
    use std::io::Write;

    let shuffle_and_deflate = |raw: &[u8], elem_size: usize| -> Vec<u8> {
        let n_elems = raw.len() / elem_size;
        let mut shuffled = vec![0_u8; raw.len()];
        for byte_idx in 0..elem_size {
            let dst = byte_idx * n_elems;
            for elem in 0..n_elems {
                shuffled[dst + elem] = raw[elem * elem_size + byte_idx];
            }
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&shuffled).unwrap();
        encoder.finish().unwrap()
    };
    let pad_hdf5_eof = |h5: &mut Vec<u8>, target_len: usize| {
        if h5.len() < target_len {
            h5.resize(target_len, 0);
            let eof = h5.len() as u64;
            h5[28..36].copy_from_slice(&eof.to_le_bytes());
            let csum = jenkins_lookup3(&h5[..44]);
            h5[44..48].copy_from_slice(&csum.to_le_bytes());
        }
    };

    let ny = 32_usize;
    let nx = 32_usize;
    let x_raw: Vec<u8> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .flat_map(f64::to_le_bytes)
        .collect();
    let y_raw: Vec<u8> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .flat_map(f64::to_le_bytes)
        .collect();
    let x_z = shuffle_and_deflate(&x_raw, 8);
    let y_z = shuffle_and_deflate(&y_raw, 8);
    let filters = vec![(FILTER_SHUFFLE, vec![8]), (FILTER_DEFLATE, vec![6])];
    let cmi_payload: Vec<u8> = (0..ny * nx).flat_map(|_| 500_i16.to_le_bytes()).collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };

    let mut h5_ref = build_edge_case_goes_hdf5(
        EdgeAxisSpec {
            len: nx,
            dtype: test_f64_dt_le(),
            payload: x_z.clone(),
            filters: filters.clone(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeAxisSpec {
            len: ny,
            dtype: test_f64_dt_le(),
            payload: y_z.clone(),
            filters: filters.clone(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeCmiSpec {
            dtype: test_int_dt_le(2, false),
            fill_raw: u16::MAX.to_le_bytes().to_vec(),
            unsigned_attr: false,
            scale: 0.001,
            offset: 0.0,
            payload: cmi_payload.clone(),
        },
    );
    pad_hdf5_eof(&mut h5_ref, 17 * 1024 * 1024 + 64);
    let (png_ref, cov_ref, _) = render_goes_frame(&h5_ref, bounds, "visible", 256).unwrap();

    for index in [
        EdgeAxisIndex::FixedArray {
            extra_trailing_chunk: None,
        },
        EdgeAxisIndex::ExtensibleArray,
        EdgeAxisIndex::BTreeV2,
    ] {
        let mut h5 = build_edge_case_goes_hdf5(
            EdgeAxisSpec {
                len: nx,
                dtype: test_f64_dt_le(),
                payload: x_z.clone(),
                filters: filters.clone(),
                unallocated_contiguous: false,
                index: index.clone(),
                declared_filtered_size: None,
            },
            EdgeAxisSpec {
                len: ny,
                dtype: test_f64_dt_le(),
                payload: y_z.clone(),
                filters: filters.clone(),
                unallocated_contiguous: false,
                index,
                declared_filtered_size: None,
            },
            EdgeCmiSpec {
                dtype: test_int_dt_le(2, false),
                fill_raw: u16::MAX.to_le_bytes().to_vec(),
                unsigned_attr: false,
                scale: 0.001,
                offset: 0.0,
                payload: cmi_payload.clone(),
            },
        );
        pad_hdf5_eof(&mut h5, 17 * 1024 * 1024 + 64);
        let (png, cov, _) = render_goes_frame(&h5, bounds, "visible", 256).unwrap();
        assert_eq!(png, png_ref);
        assert!((cov - cov_ref).abs() < 1e-6);
    }

    // FixedArray bypass regression: `num_entries = 2 > num_chunks = 1` with an undefined slot 0
    // and an uninspected trailing slot 1 (`FILTER_SZIP + FILTER_NBIT` or oversized `FILTER_SHUFFLE`)
    // must be rejected before decode.
    for (bad_filters, extra_sz) in [
        (
            vec![
                (FILTER_SZIP, vec![128 | 8, 16, 8, 16]),
                (FILTER_NBIT, vec![]),
            ],
            4_u64,
        ),
        (
            vec![(FILTER_SHUFFLE, vec![8])],
            (16 * 1024 * 1024 + 1) as u64,
        ),
    ] {
        let h5_fa_bypass = build_edge_case_goes_hdf5(
            EdgeAxisSpec {
                len: nx,
                dtype: test_int_dt_le(1, false),
                payload: Vec::new(),
                filters: bad_filters,
                unallocated_contiguous: false,
                index: EdgeAxisIndex::FixedArray {
                    extra_trailing_chunk: Some((vec![0_u8; 4], extra_sz)),
                },
                declared_filtered_size: None,
            },
            EdgeAxisSpec {
                len: ny,
                dtype: test_f64_dt_le(),
                payload: y_raw.clone(),
                filters: Vec::new(),
                unallocated_contiguous: false,
                index: EdgeAxisIndex::Auto,
                declared_filtered_size: None,
            },
            EdgeCmiSpec {
                dtype: test_int_dt_le(2, false),
                fill_raw: u16::MAX.to_le_bytes().to_vec(),
                unsigned_attr: false,
                scale: 0.001,
                offset: 0.0,
                payload: cmi_payload.clone(),
            },
        );
        let err = render_goes_frame(&h5_fa_bypass, bounds, "visible", 256).unwrap_err();
        assert!(
            err.contains("GOES fixed-grid coordinate axis filter pipeline exceeds safety limit"),
            "unexpected error for FixedArray extra-entry bypass: {err}"
        );
    }

    for bad_index in [EdgeAxisIndex::ExtensibleArray, EdgeAxisIndex::BTreeV2] {
        let h5_bad = build_edge_case_goes_hdf5(
            EdgeAxisSpec {
                len: nx,
                dtype: test_int_dt_le(1, false),
                payload: vec![0_u8; 4],
                filters: vec![
                    (FILTER_SZIP, vec![128 | 8, 16, 8, 16]),
                    (FILTER_NBIT, vec![]),
                ],
                unallocated_contiguous: false,
                index: bad_index,
                declared_filtered_size: None,
            },
            EdgeAxisSpec {
                len: ny,
                dtype: test_f64_dt_le(),
                payload: y_raw.clone(),
                filters: Vec::new(),
                unallocated_contiguous: false,
                index: EdgeAxisIndex::Auto,
                declared_filtered_size: None,
            },
            EdgeCmiSpec {
                dtype: test_int_dt_le(2, false),
                fill_raw: u16::MAX.to_le_bytes().to_vec(),
                unsigned_attr: false,
                scale: 0.001,
                offset: 0.0,
                payload: cmi_payload.clone(),
            },
        );
        let err = render_goes_frame(&h5_bad, bounds, "visible", 256).unwrap_err();
        assert!(
            err.contains("GOES fixed-grid coordinate axis filter pipeline exceeds safety limit"),
            "unexpected error for malicious 1-D axis index: {err}"
        );
    }
}

#[test]
fn fixed_array_mismatched_num_entries_enforces_2d_budgets_dqf_and_unfiltered_1d_axes() {
    use flate2::{write::ZlibEncoder, Compression};
    use hdf5_reader::messages::filter_pipeline::{FILTER_DEFLATE, FILTER_SHUFFLE};
    use std::io::Write;

    let ny = 32_usize;
    let nx = 32_usize;
    let x_axis: Vec<f64> = (0..nx)
        .map(|i| -0.14 + 0.28 * (i as f64) / ((nx - 1) as f64))
        .collect();
    let y_axis: Vec<f64> = (0..ny)
        .map(|i| 0.14 - 0.28 * (i as f64) / ((ny - 1) as f64))
        .collect();
    let x_raw: Vec<u8> = x_axis.iter().flat_map(|v| v.to_le_bytes()).collect();
    let y_raw: Vec<u8> = y_axis.iter().flat_map(|v| v.to_le_bytes()).collect();
    let bounds = Bounds {
        west: -78.0,
        east: -72.0,
        south: 30.0,
        north: 40.0,
    };

    // 1. Unfiltered 1-D FixedArray axis (`filters = []`) with `num_entries = 2 > num_chunks = 1`
    //    must be rejected before reading the FADB table.
    let h5_1d_unfiltered = build_edge_case_goes_hdf5(
        EdgeAxisSpec {
            len: nx,
            dtype: test_f64_dt_le(),
            payload: x_raw,
            filters: Vec::new(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::FixedArray {
                extra_trailing_chunk: Some((vec![0_u8; 4], 4)),
            },
            declared_filtered_size: None,
        },
        EdgeAxisSpec {
            len: ny,
            dtype: test_f64_dt_le(),
            payload: y_raw,
            filters: Vec::new(),
            unallocated_contiguous: false,
            index: EdgeAxisIndex::Auto,
            declared_filtered_size: None,
        },
        EdgeCmiSpec {
            dtype: test_int_dt_le(2, false),
            fill_raw: u16::MAX.to_le_bytes().to_vec(),
            unsigned_attr: false,
            scale: 0.001,
            offset: 0.0,
            payload: vec![0_u8; ny * nx * 2],
        },
    );
    let err_1d = render_goes_frame(&h5_1d_unfiltered, bounds, "visible", 256).unwrap_err();
    assert!(
        err_1d.contains("GOES fixed-grid coordinate axis chunks are malformed"),
        "unexpected error for unfiltered 1-D FixedArray mismatch: {err_1d}"
    );

    // 2. 2-D FixedArray `dataset_chunk_index_profile` must keep charging `call_fixed_bytes` and
    //    `raw_full_extra_bytes` even when `FAHD.num_entries != dataset_chunks`.
    let raw_u8 = vec![100_u8; ny * nx];
    let h5_paged_profile = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (ny as u32, nx as u32),
            filters: &[],
            chunks: vec![(0, 0, 0, raw_u8.clone())],
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArrayWithDeclaredEntries {
                page_bits: 1,
                declared_entries: 1_000_000_000,
            }),
            fill: 255,
            scale: 0.004,
            offset: 0.0,
        }),
        None,
        -75.0,
    );
    let parsed_paged = Hdf5File::from_bytes(&h5_paged_profile).unwrap();
    let ds_paged = parsed_paged.dataset("CMI").unwrap();
    match super::hdf5_inspect::dataset_chunk_index_profile(&parsed_paged, &ds_paged) {
        super::hdf5_inspect::ChunkIndexProfile::Direct {
            call_fixed_bytes, ..
        } => {
            assert!(
                call_fixed_bytes > 4 * 1024 * 1024 * 1024,
                "expected > 4 GiB call_fixed_bytes, got {call_fixed_bytes}"
            );
        }
        other => panic!("expected Direct profile preserving page_bits charge, got {other:?}"),
    }

    let h5_raw_profile = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
            chunk_dims: (ny as u32, nx as u32),
            filters: &[],
            chunks: vec![(0, 0, 0, raw_u8.clone())],
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArrayWithDeclaredEntries {
                page_bits: 0,
                declared_entries: 10_000_000,
            }),
            fill: 255,
            scale: 0.004,
            offset: 0.0,
        }),
        None,
        -75.0,
    );
    let parsed_raw = Hdf5File::from_bytes(&h5_raw_profile).unwrap();
    let ds_raw = parsed_raw.dataset("CMI").unwrap();
    match super::hdf5_inspect::dataset_chunk_index_profile(&parsed_raw, &ds_raw) {
        super::hdf5_inspect::ChunkIndexProfile::Direct {
            raw_full_extra_bytes,
            ..
        } => {
            assert!(
                raw_full_extra_bytes > 256 * 1024 * 1024,
                "expected > 256 MiB raw_full_extra_bytes, got {raw_full_extra_bytes}"
            );
        }
        other => panic!("expected Direct profile preserving raw_full charge, got {other:?}"),
    }

    // 3. 2-D FixedArray CMI with `num_entries = 2 != expected_entries = 1` must fail closed before
    //    reading for both unfiltered and limit-before-alloc (`FILTER_DEFLATE`) pipelines.
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&raw_u8).unwrap();
    let z_u8 = enc.finish().unwrap();
    for (filters, payload) in [
        (&[][..], raw_u8),
        (&[(FILTER_DEFLATE, &[6][..])][..], z_u8.clone()),
    ] {
        let h5_cmi = build_filtered_goes_hdf5(
            &x_axis,
            &y_axis,
            TestCmiSpec::U8Filtered(TestChunkedU8Dataset {
                chunk_dims: (ny as u32, nx as u32),
                filters,
                chunks: vec![(0, 0, 0, payload)],
                use_single_chunk_layout: false,
                index_layout: Some(TestChunkIndexLayout::FixedArrayWithDeclaredEntries {
                    page_bits: 0,
                    declared_entries: 2,
                }),
                fill: 255,
                scale: 0.004,
                offset: 0.0,
            }),
            None,
            -75.0,
        );
        let err = render_goes_frame(&h5_cmi, bounds, "visible", 256).unwrap_err();
        assert!(
            err.contains("unbounded decode scratch"),
            "unexpected error for mismatched 2-D FixedArray CMI: {err}"
        );
    }

    // 4. 2-D FixedArray DQF (`num_entries = 2 != expected_entries = 1`) must refuse unscreened
    //    rendering with `DQF_ADMISSION_REFUSED_PREFIX` rather than silently omitting DQF.
    let cmi_vals = vec![500_i16; ny * nx];
    let dqf_bad_raw = vec![2_u8; ny * nx];
    let mut enc_dqf = ZlibEncoder::new(Vec::new(), Compression::default());
    enc_dqf.write_all(&dqf_bad_raw).unwrap();
    let dqf_bad_z = enc_dqf.finish().unwrap();
    let shuffle_deflate = &[(FILTER_SHUFFLE, &[1][..]), (FILTER_DEFLATE, &[6][..])];
    for (dqf_filters, dqf_payload) in [(&[][..], dqf_bad_raw), (shuffle_deflate, dqf_bad_z)] {
        let h5_dqf = build_filtered_goes_hdf5(
            &x_axis,
            &y_axis,
            TestCmiSpec::I16Contiguous {
                values: &cmi_vals,
                scale: 0.001,
                offset: 0.0,
            },
            Some(TestChunkedU8Dataset {
                chunk_dims: (ny as u32, nx as u32),
                filters: dqf_filters,
                chunks: vec![(0, 0, 0, dqf_payload)],
                use_single_chunk_layout: false,
                index_layout: Some(TestChunkIndexLayout::FixedArrayWithDeclaredEntries {
                    page_bits: 0,
                    declared_entries: 2,
                }),
                fill: 255,
                scale: 1.0,
                offset: 0.0,
            }),
            -75.0,
        );
        let err = render_goes_frame(&h5_dqf, bounds, "visible", 256).unwrap_err();
        assert!(
            err.starts_with(DQF_ADMISSION_REFUSED_PREFIX),
            "expected fail-closed DQF refusal, got: {err}"
        );
    }

    // 5. Patch FAHD/FADB to match `hdf5-reader` 0.13.0's header-check ordering and lazy
    //    `chunk_size_len` validation so valid fill-value DQF is decoded rather than omitted, and
    //    `num_entries != expected_entries` always fails closed with `DQF_ADMISSION_REFUSED_PREFIX`.
    let h5_no_dqf = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Contiguous {
            values: &cmi_vals,
            scale: 0.001,
            offset: 0.0,
        },
        None,
        -75.0,
    );
    let (_, base_cov, _) = render_goes_frame(&h5_no_dqf, bounds, "visible", 256).unwrap();
    assert!(
        base_cov > 0.5,
        "baseline without DQF should have > 50% coverage, got {base_cov}"
    );

    let patch_fahd = |buf: &mut [u8],
                      client_id: Option<u8>,
                      entry_size: u8,
                      num_entries: Option<u64>,
                      dblk_addr: Option<u64>|
     -> usize {
        let fahd_off = buf
            .windows(4)
            .position(|w| w == b"FAHD")
            .expect("FAHD header in test HDF5");
        let orig_csum = u32::from_le_bytes(buf[fahd_off + 24..fahd_off + 28].try_into().unwrap());
        assert_eq!(
            orig_csum,
            hdf5_reader::checksum::jenkins_lookup3(&buf[fahd_off..fahd_off + 24]),
            "matched wrong FAHD bytes"
        );
        if let Some(cid) = client_id {
            buf[fahd_off + 5] = cid;
        }
        buf[fahd_off + 6] = entry_size;
        if let Some(ne) = num_entries {
            buf[fahd_off + 8..fahd_off + 16].copy_from_slice(&ne.to_le_bytes());
        }
        if let Some(addr) = dblk_addr {
            buf[fahd_off + 16..fahd_off + 24].copy_from_slice(&addr.to_le_bytes());
        }
        let csum = hdf5_reader::checksum::jenkins_lookup3(&buf[fahd_off..fahd_off + 24]);
        buf[fahd_off + 24..fahd_off + 28].copy_from_slice(&csum.to_le_bytes());
        fahd_off
    };

    // 5a. Path A: `FAHD.data_block_address = u64::MAX` with `entry_size = 0`, `num_entries = 0`,
    //     `DQF` `_FillValue = 2` decodes in `hdf5-reader` as fill values and must screen CMI to
    //     0% coverage (and report an empty Direct chunk profile), not omit DQF.
    let dqf_empty_z = {
        let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
        e.write_all(&vec![0_u8; ny * nx]).unwrap();
        e.finish().unwrap()
    };
    for (dqf_filters, dqf_payload) in [
        (&[][..], vec![0_u8; ny * nx]),
        (shuffle_deflate, dqf_empty_z.clone()),
    ] {
        let mut h5_pa = build_filtered_goes_hdf5(
            &x_axis,
            &y_axis,
            TestCmiSpec::I16Contiguous {
                values: &cmi_vals,
                scale: 0.001,
                offset: 0.0,
            },
            Some(TestChunkedU8Dataset {
                chunk_dims: (ny as u32, nx as u32),
                filters: dqf_filters,
                chunks: vec![(0, 0, 0, dqf_payload)],
                use_single_chunk_layout: false,
                index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 0 }),
                fill: 2,
                scale: 1.0,
                offset: 0.0,
            }),
            -75.0,
        );
        patch_fahd(&mut h5_pa, None, 0, Some(0), Some(u64::MAX));
        let parsed = Hdf5File::from_bytes_with_options(&h5_pa, hdf5_open_options()).unwrap();
        let dqf_ds = parsed.dataset("DQF").unwrap();
        assert_eq!(dqf_ds.read_raw_bytes().unwrap(), vec![2_u8; ny * nx]);
        assert_eq!(
            super::hdf5_inspect::dataset_chunk_index_profile(&parsed, &dqf_ds),
            super::hdf5_inspect::ChunkIndexProfile::Direct {
                dataset_chunks: 0,
                call_fixed_bytes: 0,
                raw_full_extra_bytes: 0,
            }
        );
        assert_eq!(
            inspect_dataset_region_with_tile_fallback(&parsed, &dqf_ds, 1, 0, ny, 0, nx),
            super::hdf5_inspect::RegionFilterInspection::Verified(
                super::hdf5_inspect::ChunkFilterScratch::SingleBuffer
            )
        );
        assert_eq!(
            render_goes_frame(&h5_pa, bounds, "visible", 256).unwrap_err(),
            "the selected GOES sector does not cover this map view"
        );
    }

    // 5b. Path B1: `client_id = 1`, `entry_size = 8`, `num_entries = 0 != expected_entries = 1` with
    //     valid `FADB` decodes in `hdf5-reader` via `read_raw_bytes` (`read_entries` count=0 is a
    //     no-op) and must fail closed with `DQF_ADMISSION_REFUSED_PREFIX`.
    let dqf_fill_z = dqf_empty_z;
    let dqf_fill_raw_deflate = {
        let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
        e.write_all(&vec![0_u8; ny * nx]).unwrap();
        e.finish().unwrap()
    };
    for (dqf_filters, dqf_payload) in [
        (&[][..], vec![0_u8; ny * nx]),
        (&[(FILTER_DEFLATE, &[6][..])][..], dqf_fill_raw_deflate),
        (shuffle_deflate, dqf_fill_z),
    ] {
        let mut h5_pb1 = build_filtered_goes_hdf5(
            &x_axis,
            &y_axis,
            TestCmiSpec::I16Contiguous {
                values: &cmi_vals,
                scale: 0.001,
                offset: 0.0,
            },
            Some(TestChunkedU8Dataset {
                chunk_dims: (ny as u32, nx as u32),
                filters: dqf_filters,
                chunks: vec![(0, 0, 0, dqf_payload)],
                use_single_chunk_layout: false,
                index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 0 }),
                fill: 2,
                scale: 1.0,
                offset: 0.0,
            }),
            -75.0,
        );
        patch_fahd(&mut h5_pb1, Some(1), 8, Some(0), None);
        let parsed = Hdf5File::from_bytes_with_options(&h5_pb1, hdf5_open_options()).unwrap();
        let dqf_ds = parsed.dataset("DQF").unwrap();
        assert_eq!(dqf_ds.read_raw_bytes().unwrap(), vec![2_u8; ny * nx]);
        let err = render_goes_frame(&h5_pb1, bounds, "visible", 256).unwrap_err();
        assert!(
            err.starts_with(DQF_ADMISSION_REFUSED_PREFIX),
            "Path B1 mismatched num_entries=0 DQF must fail closed, got: {err}"
        );
    }

    // 5c. Path B2: `client_id = 1`, `entry_size = 8`, `num_entries = 16 == expected_entries = 16`
    //     on `chunk_dims = (8, 8)` with `page_bits = 1` and all pages uninitialized
    //     (`page_bitmap = 0x00`) must decode fill value `2` in `hdf5-reader` and screen CMI to
    //     0% coverage without returning `ReaderUnsupported`.
    let mut h5_pb2 = build_filtered_goes_hdf5(
        &x_axis,
        &y_axis,
        TestCmiSpec::I16Contiguous {
            values: &cmi_vals,
            scale: 0.001,
            offset: 0.0,
        },
        Some(TestChunkedU8Dataset {
            chunk_dims: (8, 8),
            filters: shuffle_deflate,
            chunks: Vec::new(),
            use_single_chunk_layout: false,
            index_layout: Some(TestChunkIndexLayout::FixedArray { page_bits: 1 }),
            fill: 2,
            scale: 1.0,
            offset: 0.0,
        }),
        -75.0,
    );
    let fahd_off = patch_fahd(&mut h5_pb2, Some(1), 8, None, None);
    let fadb_off =
        u64::from_le_bytes(h5_pb2[fahd_off + 16..fahd_off + 24].try_into().unwrap()) as usize;
    assert_eq!(&h5_pb2[fadb_off..fadb_off + 4], b"FADB");
    h5_pb2[fadb_off + 14] = 0x00;
    let parsed_pb2 = Hdf5File::from_bytes_with_options(&h5_pb2, hdf5_open_options()).unwrap();
    let dqf_pb2 = parsed_pb2.dataset("DQF").unwrap();
    let pb2_sel = hdf5_reader::SliceInfo {
        selections: vec![
            hdf5_reader::SliceInfoElem::Slice {
                start: 0,
                end: ny as u64,
                step: 1,
            },
            hdf5_reader::SliceInfoElem::Slice {
                start: 0,
                end: nx as u64,
                step: 1,
            },
        ],
    };
    assert_eq!(dqf_pb2.read_raw_bytes().unwrap(), vec![2_u8; ny * nx]);
    assert_eq!(
        dqf_pb2
            .read_slice::<u8>(&pb2_sel)
            .unwrap()
            .iter()
            .copied()
            .collect::<Vec<u8>>(),
        vec![2_u8; ny * nx]
    );
    assert_eq!(
        inspect_dataset_region_with_tile_fallback(&parsed_pb2, &dqf_pb2, 1, 0, ny, 0, nx),
        super::hdf5_inspect::RegionFilterInspection::Verified(
            super::hdf5_inspect::ChunkFilterScratch::SingleBuffer
        )
    );
    assert_eq!(
        render_goes_frame(&h5_pb2, bounds, "visible", 256).unwrap_err(),
        "the selected GOES sector does not cover this map view"
    );
}
