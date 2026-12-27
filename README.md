# KALEOS Showcase — Open Avionics Crates & RPi4 BCM2711 Evidence

This repository publishes two standalone, zero-dependency, `#![no_std]`, `#![forbid(unsafe_code)]` Rust crates extracted from the KALEOS AArch64 microkernel R&D prototype, alongside unedited Raspberry Pi 4 Model B (BCM2711) UART telemetry logs and legacy architecture documents.

The microkernel itself remains closed-source while the embedded/avionics scope stabilizes. The crates here are dual-licensed under `Apache-2.0 OR MIT` so engineers can inspect real code, conformance tests, and bounded model-checking harnesses directly.

## Open Crates

| Crate | Purpose | Dependencies | `unsafe` | Tests | Kani Harnesses |
|---|---|---:|---:|---:|---:|
| [`crates/kaleos-ccsds`](crates/kaleos-ccsds) | Zero-alloc CCSDS 133.0-B-1 Space Packet, CRC-16-CCITT, ASM `0x1ACFFC1D` framing, and ECSS-E-ST-70-41C PUS-C router | 0 | 0 (`forbid`) | 61 | 14 |
| [`crates/kaleos-cap-model`](crates/kaleos-cap-model) | Reference model of KALEOS capability tokens (64-bit generation-guarded `Handle`, SipHash-2-4 mixer with constant-time compare, fixed-capacity LCRS CDT cascading revocation) | 0 | 0 (`forbid`) | 36 | 6 |

## Quick Verification (60 Seconds)

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo check --workspace --target aarch64-unknown-none
cargo kani --workspace   # requires Kani installed; enforced in CI (continue-on-error: false)
```

## Hardware Evidence & Review Docs

- [`evidence/SUMMARY.md`](evidence/SUMMARY.md) and raw unedited UART capture [`evidence/rpi4_bcm2711_avionics_hil.log`](evidence/rpi4_bcm2711_avionics_hil.log) from a physical Raspberry Pi 4 Model B (BCM2711, 4x Cortex-A72 @ 1.50 GHz) running the reduced `avionics` kernel profile:
  - Image: `kernel8_avionics.img` (`5,881,856` bytes / `5.61 MiB`, SHA-256 `B90D948F5169A33A1115EDC83F63160DC8D88D86E880CE5BD5AB423C491E9BBC`), TFTP transfer `2.66 s` (`2.11 MB/s`)
  - EL1 `avionics` footprint: `186` files, `44,616` production LOC, `333` production `unsafe` blocks, `0` `.unwrap()`/`.expect()`/`f32`/`f64`, `0` forbidden ELF symbols (`xhci`, `vlinux`, `splash`, `framebuffer`)
  - Boot faults: `PANIC=0`, `DataAbort=0`, `TOMBSTONE=0`, `[EXC] SYNC=0`
  - EGSE CCSDS/ECSS PUS-C HIL (EL0, zero-alloc): `PASS valid=10000/10000 fault_rejected=1000/1000 (err=750 tm12_nack=250) wdog=3000/3000`, `min=2,944 ns`, `avg=3,506 ns`, `max=6,648 ns`
  - 100,000-sample synchronous EL0 IPC WCET (`errors=0`): `min=1,930 cyc` (`1,286 ns`), `p50=2,105 cyc` (`1,403 ns`), `avg=2,138 cyc`, `p95=2,199 cyc`, `p99=2,324 cyc` (`1,549 ns`), `p99.9=2,324 cyc`, `p99.99=3,325 cyc`, `max=7,732 cyc` (`5,154 ns`)
- [`docs/EXTERNAL_REVIEW_GUIDE.md`](docs/EXTERNAL_REVIEW_GUIDE.md) — reproduction steps, raw-log grep commands, and 5 critical review questions.
- [`docs/DEMO_RECORDING_CHECKLIST.md`](docs/DEMO_RECORDING_CHECKLIST.md) — 3-minute unedited single-take hardware demo checklist.

## Additional Architecture & Evaluation Documents

Earlier showcase documentation is retained for reference (note: some documents reflect earlier full-profile snapshots rather than the reduced `avionics` profile above):

- [`BENCHMARKS.md`](BENCHMARKS.md)
- [`VERIFICATION.md`](VERIFICATION.md)
- [`EVALUATION_GUIDE.md`](EVALUATION_GUIDE.md)
- [`COMPLIANCE.md`](COMPLIANCE.md)
- [`WHITEPAPER.md`](WHITEPAPER.md)

## Known Limitations

- **Single silicon target:** Hardware telemetry is from Raspberry Pi 4 Model B (BCM2711) only. No multi-SoC qualification has been performed.
- **Not a full-kernel functional correctness proof:** Kani harnesses perform bounded model checking (CBMC) on standalone invariants and models; this is not equivalent to seL4's Isabelle/HOL full functional correctness proof.
- **No external security audit or certification:** Not DO-178C, ECSS Category B, or ISO 26262 certified.
- **Hybrid EL1/EL0 transition:** While the `avionics` profile strips USB/xHCI, video, camera, wireless, framebuffer, and Linux compatibility (`vlinux`), core platform drivers (MMU, GIC, timer, PL011, watchdog, EMMC2/virtio-blk) remain in EL1.
- **Light background load during WCET run:** The 100,000-sample WCET histogram was collected with Core 1 (`egse_service`, `storage_service`) and Core 2 (`network_service`) running idle/standby loops, not under saturated Ethernet/DMA load.

## License

The crates under `crates/` and CI/review docs added with them are dual-licensed under [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.
