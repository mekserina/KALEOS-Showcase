# Hardware Evidence Summary — RPi4 (BCM2711) `avionics` Profile

Raw unedited UART log: [`rpi4_bcm2711_avionics_hil.log`](rpi4_bcm2711_avionics_hil.log) (837 lines, 72,540 bytes, captured via `COM58 @ 115200` blackbox logger).

## Build & TCB Configuration

| Field | Measured Value |
|---|---|
| Hardware | Raspberry Pi 4 Model B (BCM2711, 4x Cortex-A72 @ 1.50 GHz) |
| Kernel profile | `--no-default-features --features avionics` (`aarch64-unknown-none-softfloat`) |
| Image file | `kernel8_avionics.img` (`5,881,856` bytes / `5.61 MiB`) |
| Image SHA-256 | `B90D948F5169A33A1115EDC83F63160DC8D88D86E880CE5BD5AB423C491E9BBC` |
| TFTP transfer | `5,881,856` bytes in `2.66 s` (`2.11 MB/s`) |
| Active EL1 source | `186` files, `44,616` production LOC |
| Production `unsafe` blocks | `333` (limit `<= 335`) |
| EL1 `.unwrap()` / `.expect()` / `f32`/`f64` | `0` / `0` / `0` |
| Forbidden ELF symbols (`xhci`, `vlinux`, `splash`, `framebuffer`) | `0` (`rust-nm`) |
| Boot faults | `PANIC=0`, `DataAbort=0`, `TOMBSTONE=0`, `[EXC] SYNC=0` |
| SMP bringup | Core 0 + Core 1..3 online (`[DIAG] All 3 Secondary Core(s) successfully booted and ALIVE!`) |

## EGSE CCSDS 133.0-B-1 / ECSS PUS-C HIL Self-Test

Executed inside EL0 `egse_service` (dynamic PID 32, zero heap allocation, `[u8; 256]` stack buffers):

- `4,000 x TC(17,1)` Ping -> `TM(17,2)` verified
- `3,000 x TC(3,25)` Housekeeping -> `HousekeepingReport::decode` verified
- `3,000 x TC(8,1)` `KickWatchdog` -> `TM(1,7)` + `watchdog_feed_count == 3000`
- `1,000` fault-injection packets:
  - `250` CRC last-byte flips -> `Err(())`
  - `250` truncated 6-byte frames -> `Err(())`
  - `250` corrupted ASM / garbage bytes -> `Err(())`
  - `250` invalid PUS service `255` -> ECSS `TM(1,2) AcceptanceFailure(UnsupportedService)` NACK

| Result | `valid` | `fault_rejected` (`err` / `tm12_nack`) | `wdog` | `min_ns` | `avg_ns` | `max_ns` |
|---|---:|---:|---:|---:|---:|---:|
| PASS | `10,000 / 10,000` | `1,000 / 1,000` (`750` / `250`) | `3,000 / 3,000` | `2,944` | `3,506` | `6,648` |

## 100,000-Sample Synchronous IPC WCET & Jitter

Two-process EL0 Combined Call/Reply IPC (`ipc_bench` PID 15 <-> `echo_server` PID 14 on Core 3, zero heap allocation in measurement loop, 16-bucket histogram + exact top-128 tail tracker):

| Metric | Cycles (`1.50 GHz`) | Time (`ns`) |
|---|---:|---:|
| `samples` / `errors` | `100,000` / `0` | — |
| `min` | `1,930` | `1,286` |
| `p50` | `2,105` | `1,403` |
| `avg` | `2,138` | `1,425` |
| `p95` | `2,199` | `1,466` |
| `p99` | `2,324` | `1,549` |
| `p99.9` *(exact top-128)* | `2,324` | `1,549` |
| `p99.99` *(exact top-128)* | `3,325` | `2,216` |
| `max` *(exact)* | `7,732` | `5,154` |

Histogram (`[WCET-HIST]`):
`b0 (<2k): 2` | `b1 (<2.2k): 95,089` | `b2 (<2.4k): 4,887` | `b3 (<2.6k): 3` | `b4 (<2.8k): 1` | `b6 (<3.5k): 12` | `b8 (<5k): 3` | `b9 (<6k): 1` | `b10 (<8k): 2` | `b11..b15 (>=8k): 0`.

## Known Limitations

- SD card was not initialized (`SDHCI Command Flag Error`); `storage_service` ran on RamFS `/` + CitadelCoW `/data`.
- Ethernet physical link was in standby (cable connected directly to host TFTP interface, no external traffic flood).
- `build.rs` logged `sha=unknown` because the build ran inside a detached git worktree without metadata access.
- Single hardware unit tested (Raspberry Pi 4 Model B). Not certified for flight/safety-critical deployment.
