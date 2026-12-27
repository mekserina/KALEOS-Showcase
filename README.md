![KaleOS](assets/intro/banner.webp)

# KaleOS

**A capability-based microkernel operating system for the Raspberry Pi 4, written from scratch in Rust.**

[![CI](https://github.com/mekserina/KALEOS-Showcase/actions/workflows/ci.yml/badge.svg)](https://github.com/mekserina/KALEOS-Showcase/actions/workflows/ci.yml)

[Türkçe](README.tr.md) · [Open crates](#open-crates) · [Hardware evidence](#hardware-evidence--review-docs) · [Review guide](docs/EXTERNAL_REVIEW_GUIDE.md) · [Known limitations](#known-limitations)

KaleOS boots directly on the Raspberry Pi 4, with no Linux underneath. The kernel handles scheduling, memory, capabilities and message passing. Storage, networking, sound, graphics and the desktop run as separate user-space processes. A process can map hardware only with a signed capability; the [published UART log](evidence/rpi4_bcm2711_avionics_hil.log) shows the kernel refusing requests that lack one.

![The Şafak desktop](assets/intro/desktop.webp)

*Şafak ("dawn"), the KaleOS desktop. Apart from the title image, the pictures on this page are frames, some of them enlarged, from a screen recording of a physical Raspberry Pi 4. The interface is in Turkish.*

## How It Is Built

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/intro/architecture_dark.svg">
  <img alt="KaleOS architecture: applications and services run in user space and reach the kernel through system calls" src="assets/intro/architecture_light.svg">
</picture>

## What It Does Today

- **Drivers outside the kernel.** Wi-Fi, Bluetooth, sound, the V3D GPU, the camera, hardware video decoding and the storage service with its SD card driver run in user space (EL0). USB and the core platform drivers are still in the kernel, which also keeps its own copy of the SD card driver.
- **Memory protection.** Writable pages are never executable, `fork` shares memory copy-on-write, and Linux programs load at randomised addresses.
- **WebAssembly sandbox.** Modules are validated before they run and can call only what they were granted. An out-of-bounds access stops the module, not the system.
- **Linux programs.** AArch64 builds of Bash, Python 3 and Node.js run through a compatibility layer, isolated from native processes.
- **Networking.** The built-in TLS client checks the server's certificate chain, host name and validity dates, and closes the connection if any of them fails.
- **A complete desktop.** Window manager, file manager, browser, terminal, code editor, paint, calculator, music and video players, and an installer that shows the permissions an app asks for.

| | |
|:---:|:---:|
| ![Application launcher](assets/intro/launcher.webp)<br>Application launcher | ![Dark theme and settings](assets/intro/dark_theme.webp)<br>Settings, dark theme |
| ![Notepad running a script](assets/intro/notepad.webp)<br>Notepad running KaleScript, the built-in scripting language | ![Calculator plotting a function and its derivative](assets/intro/calculator.webp)<br>Calculator plotting a function and its derivative |
| ![3D Studio](assets/intro/studio_3d.webp)<br>3D Studio, drawn by the VideoCore VI GPU | ![Paint with a 3D scene](assets/intro/paint.webp)<br>Paint with a 3D scene |
| ![Sandbox security test](assets/intro/wasm_trap.webp)<br>A module with 64 KiB of memory tries to read address 4 MiB and is stopped | ![Python 3 and Node.js in the terminal](assets/intro/terminal.webp)<br>Python 3 and Node.js in the terminal |

## What Is in This Repository

The KaleOS kernel and services are closed source for now. This repository publishes three standalone crates taken from the project, which you can build, test and model-check yourself, together with unedited Raspberry Pi 4 UART and FlatSat evidence logs.

The pictures above show the full desktop system. The measurements below come from the `avionics` profile, a reduced build without a display.

## Open Crates

| Crate | Purpose | Dependencies | `unsafe` | Tests | Kani Harnesses |
|---|---|---:|---:|---:|---:|
| [`crates/kaleos-ccsds`](crates/kaleos-ccsds) | Zero-alloc CCSDS 133.0-B-1 Space Packet, CRC-16-CCITT, ASM `0x1ACFFC1D` framing, and ECSS-E-ST-70-41C PUS-C router | 0 | 0 (`forbid`) | 61 | 14 |
| [`crates/kaleos-cap-model`](crates/kaleos-cap-model) | Reference model of KaleOS capability tokens (64-bit generation-guarded `Handle`, SipHash-2-4 mixer with constant-time compare, fixed-capacity LCRS CDT cascading revocation) | 0 | 0 (`forbid`) | 36 | 6 |
| [`crates/kaleos-wcet`](crates/kaleos-wcet) | Zero-alloc WCET 16-bucket histogram, exact top-128 tail tracker, monotonic percentile summary, and integer cycle-to-ns converter | 0 | 0 (`forbid`) | 14 | 6 |

Each crate has its own README and a runnable example: [`ping`](crates/kaleos-ccsds/examples/ping.rs), [`revoke`](crates/kaleos-cap-model/examples/revoke.rs), and [`histogram`](crates/kaleos-wcet/examples/histogram.rs). All three crates build with Rust 1.78 or newer.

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
- Live FlatSat Ethernet UDP loop (`evidence/rpi4_bcm2711_flatsat_udp.log`, [`scripts/egse_ground_station.py`](scripts/egse_ground_station.py)):
  - Host PC ↔ Gigabit Ethernet UDP:4010 ↔ EL0 `network_service` (Core 2, `--no-default-features --features avionics`, VNC/Audio stripped, TCP `5900` closed, OOB Rescue TCP `2323` open) ↔ capability-gated IPC (`0xA8..=0xAC`) ↔ EL0 `egse_service` (Core 1)
  - Image: `5,763,072` bytes (`5.50 MiB`, SHA-256 `683601ADF4BE20F7AA737E9858CFF9E7838F9AB74A7A7C0C60E5D17A8BBBBDB0`), `TFTP 2.48 s`, `PANIC=0`, `DataAbort=0`, `Denied legacy SendIpc=0`
  - Result: `PASS ping=100/100 hk=10/10 wdog=10/10(delta=10) fault_drop=15/15(err_delta=15) tm12_nack=5/5` (`lost=0`, live BCM2711 SoC temp `62.7 C -> 63.2 C`)
  - End-to-end RTT (`us`): `min=1,037`, `p50=1,448`, `p95=1,996`, `p99=2,463`, `max=2,463` (down from `p50=15,889 us`, `max=31,941 us` before removing Core 2 idle 8 ms sleep quantization)
  - Ground-station self-test (no hardware required): `python scripts/egse_ground_station.py --self-test`
- Sprint 3 loaded WCET A/B & autonomous fault recovery (RPi4 BCM2711, `5,767,168` B, SHA-256 `12D8DA5863892428613ED4E511192A6B829CE10C74D2AE3444F229385F665311`, `PANIC=0`):
  - Loaded 100k Core 3 IPC WCET ([`evidence/rpi4_bcm2711_loaded_wcet.log`](evidence/rpi4_bcm2711_loaded_wcet.log)) under active 6.00 s FlatSat UDP flood (`9,811/9,811` OK, `lost=0`, `1,635.1 pps`, RTT `p50=522 us`, `p99=923 us`): `p50=2,268 cyc` (`1,512 ns`, `+5.6%` vs idle `2,148`), `p99=2,540 cyc` (`1,693 ns`, `+6.1%` vs idle `2,394`), `max=6,801 cyc` (`4,534 ns`), `errors=0`
  - Autonomous fault recovery ([`evidence/rpi4_bcm2711_fault_recovery.log`](evidence/rpi4_bcm2711_fault_recovery.log)): `kill 32` (`egse_service`) -> kernel supervision auto-respawned `PID 33`, re-passed `10,000/10,000` HIL, reclaimed stale UDP `4010` socket, and brought UDP `4010` back ONLINE in **`10 ms`** UART time (`REAPER` reclaimed PID 32 memory); post-recovery FlatSat UDP `PASS 100/100` (`lost=0`, RTT `min=396 us`, `p50=493 us`, `max=947 us`)
  - Hardware EL0 `DataAbort` isolation ([`evidence/rpi4_bcm2711_el0_data_abort_recovery.log`](evidence/rpi4_bcm2711_el0_data_abort_recovery.log), opt-in `--features fault-inject-test`, disabled in default builds): intentional `STR XZR, [0x40]` inside EL0 `egse_service` (PID 32) triggered `[Sentinel] SECURITY BREACH: PID 0x20 Violation at VA 0x40` -> **`PANIC=0`**, autonomous `PID 33` respawn + `10,000/10,000` HIL + stale UDP `4010` reclaim in **`92 ms`** UART time -> post-crash FlatSat UDP `PASS 100/100` (`lost=0`, RTT `p50=495 us`, `max=665 us`)
  - 3-minute 4-worker FlatSat UDP soak test ([`evidence/rpi4_bcm2711_soak_3min.log`](evidence/rpi4_bcm2711_soak_3min.log), clean production build): **`1,390,837 / 1,390,837` frames OK (`0` lost, `7,720.6 pps`)**, UDP RTT `p50=467 us`, `p99=931 us`, **Free RAM `6,747,468 KB -> 6,747,468 KB` (`0 KB` delta)**, temp `65.6 C -> 66.6 C`, `PANIC=0`, plus 3 periodic 100k Core 3 WCET runs (`avg=2,247 cyc`, `p50=2,264–2,265 cyc`, `p95=2,394 cyc`, `p99=2,532–2,535 cyc`, `max=7,508–8,503 cyc`, `errors=0`)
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
- **Soak test scope:** Endurance testing covered `180.1 s` with 4 concurrent request-response UDP workers (`7,720.6 pps`, `1,390,837/1,390,837` OK, `0` lost); full 1 Gbps line-rate Ethernet/DMA burst saturation and multi-hour thermal burn-in remain untested.

## License

The crates under `crates/` and CI/review docs added with them are dual-licensed under [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.

All other documents and images: © 2026 Mekserina Karaosmanoğlu.

## Author

KaleOS is designed and developed by **Mekserina Karaosmanoğlu** ([@mekserina](https://github.com/mekserina)).
