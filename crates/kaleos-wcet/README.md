# `kaleos-wcet`

Zero-allocation `#![no_std]` WCET latency histogram, exact top-`T` tail tracker, and integer cycle-to-nanosecond converter extracted from the KaleOS `avionics` IPC benchmark pipeline.

- **Dependencies:** 0
- **`unsafe`:** forbidden (`#![forbid(unsafe_code)]`)
- **Floating point:** none
- **MSRV:** Rust `1.78`
- **License:** `Apache-2.0 OR MIT`

## Usage

```bash
cargo test -p kaleos-wcet
cargo run -p kaleos-wcet --example histogram
cargo kani -p kaleos-wcet
```

## Kani Harnesses (6)

1. `proof_empty_tracker_returns_none`
2. `proof_record_preserves_min_max_and_bucket_sum`
3. `proof_top_tail_tracks_exact_maximum`
4. `proof_histogram_percentile_bounded_by_min_max`
5. `proof_summary_monotonicity`
6. `proof_cycles_to_ns_zero_guards_and_error_isolation`
