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

## Live FlatSat UDP Loop (Sprint 2B — RPi4 BCM2711 Ethernet UDP:4010)

Raw unedited ground-station output: [`rpi4_bcm2711_flatsat_udp.log`](rpi4_bcm2711_flatsat_udp.log) (reproducible self-test: `python scripts/egse_ground_station.py --self-test`).

End-to-end physical hardware loop: **Host PC (`egse_ground_station.py`) <-> Gigabit Ethernet UDP:4010 <-> EL0 `network_service` (Core 2, VNC/Audio stripped) <-> capability-gated IPC (`0xA8..=0xAC`) <-> EL0 `egse_service` (Core 1, PID 32)**.

| Field | Measured Value (Sprint 2B) |
|---|---|
| Image file | `kernel8_avionics.img` (`5,763,072` bytes / `5.50 MiB`, −`126,976` B vs Sprint 2A) |
| Image SHA-256 | `683601ADF4BE20F7AA737E9858CFF9E7838F9AB74A7A7C0C60E5D17A8BBBBDB0` |
| TFTP transfer | `5,763,072` bytes in `2.48 s` (`2.21 MB/s`) |
| Active EL1 source | `186` files, `44,637` production LOC, `333/335` `unsafe`, `0` `.unwrap()`/`.expect()`/`f32`/`f64`, `0` forbidden ELF symbols |
| TCP ports | `5900` (VNC): **CLOSED** (stripped); `2323` (OOB Rescue): **OPEN** |
| Boot faults / denied IPC | `PANIC=0`, `DataAbort=0`, `InstructionAbort=0`, `TOMBSTONE=0`, `[EXC] SYNC=0`, `Denied legacy SendIpc=0` |
| Core 3 100k IPC WCET | `min=1,927 cyc` (`1,284 ns`), `p50=2,159 cyc` (`1,439 ns`), `p99=2,396 cyc` (`1,597 ns`), `max=7,650 cyc` (`5,100 ns`), `errors=0` |
| `EGSE-HIL` (on-board) | `PASS valid=10,000/10,000 fault_rejected=1,000/1,000 (err=750 tm12_nack=250) wdog=3,000/3,000` |
| Live FlatSat UDP test | `PASS ping=100/100 hk=10/10 wdog=10/10(delta=10) fault_drop=15/15(err_delta=15) tm12_nack=5/5` (`lost=0`, live SoC temp `62.7 C -> 63.2 C`, uptime `38 s -> 40 s`) |

### FlatSat Ethernet UDP RTT Optimization (Sprint 2A vs Sprint 2B)

Removing the idle `sys_sleep(1)` (8 ms scheduler tick quantization) on Core 2 in the `avionics` profile and draining up to 16 IPC messages per loop iteration reduced end-to-end UDP round-trip latency by 11x at median and 13x at p99/max:

| RTT Metric (`100` `TC(17,1)` -> `TM(17,2)` pings) | Sprint 2A (8 ms idle sleep) | Sprint 2B (burst drain + yield) |
|---|---:|---:|
| `min` | `7,713 us` | **`1,037 us`** |
| `p50` | `15,889 us` | **`1,448 us`** |
| `p95` | `24,083 us` | **`1,996 us`** |
| `p99` | `31,941 us` | **`2,463 us`** |
| `max` | `31,941 us` | **`2,463 us`** |

## Known Limitations

- SD card was not initialized (`SDHCI Command Flag Error`); `storage_service` ran on RamFS `/` + CitadelCoW `/data`.
- Ethernet physical link was in standby (cable connected directly to host TFTP interface, no external traffic flood).
- `build.rs` logged `sha=unknown` because the build ran inside a detached git worktree without metadata access.
- Single hardware unit tested (Raspberry Pi 4 Model B). Not certified for flight/safety-critical deployment.
