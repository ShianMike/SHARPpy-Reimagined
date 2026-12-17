# Benchmark Results — Range Transfer Validation, Headers, Body Streaming, and Session Bindings (Wave T)

- **Date:** 2026-12-17
- **Branch:** `perf/range-transfer-requests-and-sessions`
- **Base commit:** `e898e9560bbdb97a6bf94d10964e04495029618a` (`origin/main`)
- **CPU / OS:** 12th Gen Intel(R) Core(TM) i5-1235U, Microsoft Windows 11 Home Single Language 10.0.26300
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build & Execution:** `cargo test --release --locked --manifest-path rust/sharpmod-rs/Cargo.toml --lib -- <harness> --nocapture --test-threads=1`
- **Methodology:** Paired `AB` / `BA` alternating runs (`2` warmup iterations + `7` measured pairs) on deterministic inputs using `std::hint::black_box`, comparing `e898e956` reference logic against the optimized Wave T implementations. Speedup ratios are computed from unrounded medians before display rounding. `<harness>` denotes the temporary paired timing functions stripped cleanly prior to committing.

## Results Summary (Descending Speedup)

| Benchmark | Workload | Base Median | Opt Median | Speedup | Pair Wins |
| --- | --- | ---: | ---: | ---: | ---: |
| `range_transfer::validate_plan_1000_x20` | 20 validations of a 1,000-range ascending GRIB byte plan (`HashSet` vs linear sorted check) | `0.8363 ms` | `0.0229 ms` | `36.52x` | `7/7` |
| `range_bindings::native_body_single_256k_x25` | 25 single-frame `256 KiB` body transfers (copy into `Vec::new()` vs direct owned move) | `4.2587 ms` | `0.1766 ms` | `24.11x` | `7/7` |
| `range_bindings::native_body_assemble_256k_x25` | 25 multi-frame `64 × 4 KiB` body assemblies (unreserved `Vec::new()` vs single `reserve(chunk_size)`) | `3.3680 ms` | `0.2116 ms` | `15.92x` | `7/7` |
| `range_bindings::python_body_1000_chunks_and_headers` | 1,000 `PyBytes` chunk pulls + 25×8 response-header normalizations (`call_method0("__next__")` + generic extract vs `PyIterator::next` + `PyBytes` fast path + interned keys) | `0.1974 ms` | `0.0569 ms` | `3.47x` | `7/7` |
| `range_transfer::headers_and_content_range_10000` | 10,000 HTTP `Range`/`If-Range` request header builds and `Content-Range` parses | `2.6662 ms` | `1.7984 ms` | `1.48x` | `7/7` |

## Raw 7-Sample Timings (ms)

- `range_transfer::validate_plan_1000_x20`:
  - `base`: `[0.7445, 0.7581, 0.8347, 0.9762, 0.8363, 0.9637, 0.8540]`
  - `opt`: `[0.0225, 0.0229, 0.0236, 0.0229, 0.0246, 0.0229, 0.0364]`
- `range_bindings::native_body_single_256k_x25`:
  - `base`: `[4.6964, 4.8257, 4.1986, 4.0305, 5.6063, 4.2587, 4.1642]`
  - `opt`: `[0.2575, 0.1766, 0.1886, 0.1280, 0.1891, 0.1270, 0.1732]`
- `range_bindings::native_body_assemble_256k_x25`:
  - `base`: `[3.2584, 5.0716, 5.1445, 3.2728, 2.8210, 3.3680, 5.4724]`
  - `opt`: `[0.2625, 0.2612, 0.1979, 0.2116, 0.1902, 0.1823, 0.2776]`
- `range_bindings::python_body_1000_chunks_and_headers`:
  - `base`: `[0.2027, 0.1978, 0.1963, 0.1974, 0.1949, 0.2009, 0.1928]`
  - `opt`: `[0.0582, 0.0516, 0.0610, 0.0516, 0.0609, 0.0523, 0.0569]`
- `range_transfer::headers_and_content_range_10000`:
  - `base`: `[2.4140, 2.5928, 2.6662, 2.7936, 2.8201, 2.9547, 2.5525]`
  - `opt`: `[1.6373, 1.8621, 1.7532, 1.7984, 2.0542, 1.8680, 1.6345]`

## Memory & Allocation Tradeoffs

- `range_transfer.rs`: `validate_plan` performs zero heap allocations on strictly ascending byte-range plans (matching typical GRIB `.idx` order) while lazily allocating `HashSet::with_capacity(plan.len())` when an unsorted or duplicate-start element appears; `acquire_parallel_pool_for_pid` binds the shared Rayon pool to its creating PID and allocates an isolated temporary pool across a `fork()` PID change.
- `range_transfer/requests.rs` & `range_transfer/compat.rs`: Request headers use stack-allocated arrays (`[(String, String); 2]` and `[(String, String); 1]`), `format_range_header` writes ASCII decimal digits into a single `String::with_capacity(48)` buffer, `content_range` parses ASCII bytes directly while preserving exact leading-`+` parity, `compat::download` iterates plans via zero-allocation iterators instead of cloning `Vec<Option<ByteRange>>`, and local file copy clamps buffer size to `max_range.max(1)` instead of up to 16 MiB for small subsets.
- `range_bindings.rs`, `range_bindings/compat.rs`, & `range_bindings/sessions.rs`: `NativeBody::next` moves the initial owned chunk directly without cloning when `>= chunk_size` or followed by EOF, reserving `chunk_size` at most once when a second frame arrives; `NativeTransport::get` takes ownership of `response.headers` via `std::mem::take`; `PythonBody::next` stores `Py<PyIterator>` directly (`PyIter_Next`) with `PyBytes`/`PyByteArray` zero-copy-to-Vec fast paths; `Sessions::get` pre-sizes header maps and lowercases keys in-place only when ASCII uppercase bytes exist, alongside `pyo3::intern!` keys across the bindings boundary.
