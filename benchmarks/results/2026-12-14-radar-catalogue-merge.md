# Merging the OPERA radar catalogue

A baseline profile with the repository snapshot put the merge at roughly 0.73 ms and OPERA parsing at 0.19 ms. The 11 bundled MRRL records could trigger 1,408 WGS84 distance calculations. Distance cannot affect the result for antennas with incompatible countries or names, so compare those first.

| Workload | Pairs | Before ms | After ms | Time change |
| --- | ---: | ---: | ---: | ---: |
| empty | 61 | 0.043 | 0.043 | -0.9% |
| snapshot | 61 | 0.728 | 0.081 | -88.8% |
| duplicates | 61 | 0.807 | 0.094 | -88.4% |
| large | 61 | 5.826 | 0.775 | -86.7% |
| parse-and-merge | 61 | 0.940 | 0.236 | -74.8% |

## Reproduce

Use main at `ae4c1ab3` and this version of `radar_provider::merge_sites` on the same inputs. Measurements used rustc 1.99.1 on Windows x64, optimization level 3, thin LTO, one codegen unit and locked dependencies. Read the 145 records from `docs/radar-opera-stations-2026-11-09.csv`. Construct a `features` array using wigos_id as id, Point geometry with numeric longitude then latitude, and properties containing name and parameter-name. Split advertised_parameters at each pipe character. Serialize once. Use the existing `opera_radar::parse_sites` to select 128 sites. Use `radar_sites::sites()` for the 250 bundled records.

- empty passes an empty OPERA vector.
- snapshot clones the parsed vector and calls merge_sites.
- duplicates appends each of the 11 bundled MRRL records to the snapshot before timing.
- large cycles the 128 parsed entries to 1,000 for a synthetic stress test. The repeated IDs only exercise the merge step.
- parse-and-merge decodes the resident feature JSON and passes the returned vector into merge_sites directly.

All merge-only timers include cloning the incoming vector. Measure three warmup pairs and 61 pairs of alternating order with `Instant`. Apply `black_box` to inputs and outputs. Drop results after timing. Report elapsed medians. Network and file access are excluded.

Compare serialized results in order. For each MRRL site try latitude offsets 0, 0.004, 0.0045, 0.005, 0.1 and 5 degrees, each with original, FR, unrelated and absent country and with original, uppercase, different and absent name. These 1,056 combinations matched. Run `cargo test --locked --manifest-path rust/weather-core/Cargo.toml --lib radar_provider`.
