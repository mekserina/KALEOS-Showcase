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

## Sprint 3: Loaded 100k WCET A/B Test & Autonomous Fault Recovery (RPi4 BCM2711)

Both experiments below ran on the **same** live Raspberry Pi 4 `avionics` build:

| Field | Measured Value (Sprint 3) |
|---|---|
| Image file | `kernel8_avionics.img` (`5,767,168` bytes / `5.50 MiB`) |
| Image SHA-256 | `12D8DA5863892428613ED4E511192A6B829CE10C74D2AE3444F229385F665311` |
| TFTP transfer | `5,767,168` bytes in `2.64 s` (`2.08 MB/s`) |
| Active EL1 source | `186` files, `44,662` production LOC, `333/335` `unsafe`, `0` `.unwrap()`/`.expect()`/`f32`/`f64`, `0` forbidden ELF symbols |
| Boot faults / denied IPC | `PANIC=0`, `DataAbort=0`, `InstructionAbort=0`, `TOMBSTONE=0`, `[EXC] SYNC=0`, `Denied legacy SendIpc=0` |

### Idle vs Loaded 100,000-Sample Core 3 IPC WCET

Raw evidence: [`rpi4_bcm2711_loaded_wcet.log`](rpi4_bcm2711_loaded_wcet.log).

During the loaded run, the host ground station drove a continuous 6.00 s FlatSat CCSDS UDP flood (`UDP:4010`) through Core 2 (`network_service`, GENET v5 DMA) and Core 1 (`egse_service`) while Core 3 executed the 100,000-sample synchronous IPC benchmark (`respawn 15`):

- Concurrent FlatSat UDP flood (`--flood-sec 6.0`): **`PASS sent=9,811 ok=9,811 lost=0`** (`1,635.1 pps`), RTT `min=158 us`, `p50=522 us`, `p95=685 us`, `p99=923 us`, `max=10,773 us`, SoC temp `65.2 C`, uptime `53 s`.
- Zero benchmark errors (`errors=0`), zero kernel faults (`PANIC=0`, `DataAbort=0`, `[EXC] SYNC=0`).

| Metric (`100,000` samples, `1.50 GHz`) | Idle Boot (Core 1/2 standby) | Loaded (Active FlatSat UDP Flood) | Delta |
|---|---:|---:|---:|
| `min` | `1,951 cyc` (`1,300 ns`) | `1,957 cyc` (`1,304 ns`) | `+6 cyc` (`+0.3%`) |
| `avg` | `2,190 cyc` | `2,250 cyc` | `+60 cyc` (`+2.7%`) |
| `p50` | `2,148 cyc` (`1,432 ns`) | `2,268 cyc` (`1,512 ns`) | `+120 cyc` (`+5.6%`) |
| `p95` | `2,370 cyc` | `2,395 cyc` | `+25 cyc` (`+1.1%`) |
| `p99` | `2,394 cyc` (`1,596 ns`) | `2,540 cyc` (`1,693 ns`) | `+146 cyc` (`+6.1%`) |
| `p99.9` *(exact top-128)* | `2,406 cyc` (`1,604 ns`) | `2,540 cyc` (`1,693 ns`) | `+134 cyc` (`+5.6%`) |
| `p99.99` *(exact top-128)* | `3,366 cyc` | `3,422 cyc` | `+56 cyc` (`+1.7%`) |
| `max` *(exact)* | `7,538 cyc` (`5,025 ns`) | `6,801 cyc` (`4,534 ns`) | `−737 cyc` |
| `errors` | `0` | `0` | `0` |

Loaded histogram (`[WCET-HIST]`):
`b0 (<2k): 1` | `b1 (<2.2k): 25,627` | `b2 (<2.4k): 71,060` | `b3 (<2.6k): 3,275` | `b4 (<2.8k): 16` | `b6 (<3.5k): 15` | `b7 (<4k): 4` | `b8 (<5k): 1` | `b10 (<8k): 1` | `b11..b15 (>=8k): 0`.

### Fault-Injection & Autonomous Supervision Recovery

Raw evidence: [`rpi4_bcm2711_fault_recovery.log`](rpi4_bcm2711_fault_recovery.log).

`egse_service` (PID 32) was deliberately terminated via OOB Rescue (`kill 32` on Core 2 TCP `2323`):

1. `12:59:50.405` — PID 32 terminated (`[REGISTRY] PID 32 sonlandi, 1 servis kaydi dusuruldu`).
2. `12:59:50.407` — Kernel supervision automatically initiated recovery (`[Supervision] Auto-recovering PID 32 ('egse_service') [tier=1]...`, no manual respawn command issued).
3. `12:59:50.412` — Respawned on Core 1 as **`PID 33`** (`kaleos.egse -> PID 33`).
4. `12:59:50.414` — On-board `EGSE-HIL` self-test passed (`valid=10000/10000 fault_rejected=1000/1000 wdog=3000/3000`, `avg=3,626 ns`).
5. `12:59:50.415` — `network_service` reclaimed the stale UDP socket owned by dead PID 32 (`[NetService][UDP] Reclaimed 1 stale socket(s) on port 4010 (dead owner) for PID 33.`) and FlatSat UDP `4010` returned ONLINE (**`10 ms` UART elapsed**).
6. `12:59:50.708` — Kernel `REAPER` freed PID 32's memory (`bos: 6,747,388 KB`).
7. Post-recovery FlatSat UDP verification: **`PASS ping=100/100 hk=10/10 wdog=10/10(delta=10) fault_drop=15/15(err_delta=15) tm12_nack=5/5`** (`lost=0`, RTT `min=396 us`, `p50=493 us`, `p95=694 us`, `p99=947 us`, `max=947 us`, SoC temp `64.2 C`).
8. Kernel isolation: `PANIC=0`, `DataAbort=0`, `InstructionAbort=0`, `TOMBSTONE=0`, `[EXC] SYNC=0`; Core 2 OOB Rescue remained responsive throughout.

## Sprint 5: Real Hardware EL0 `DataAbort` Isolation & Autonomous Recovery

Raw unedited UART capture + post-recovery FlatSat UDP output: [`rpi4_bcm2711_el0_data_abort_recovery.log`](rpi4_bcm2711_el0_data_abort_recovery.log).

An opt-in test build (`egse-service --features fault-inject-test`, **disabled by default** in production images) executed an intentional unmapped page-0 write (`STR XZR, [0x40]`) inside EL0 `egse_service` (PID 32, Core 1) upon receiving a valid CRC-16-CCITT CCSDS `TC(8,1)` frame (`magic=0xDEADFA17`) over Gigabit Ethernet UDP `4010`:

| Field | Measured Value |
|---|---|
| Test image (`fault-inject-test`) | `kernel8_avionics.img` (`5,767,168` bytes, SHA-256 `ADB1D1297CEAEC271E9F16E3E415E10BFC6D51D52CD3FAD45DF326E1FCFE549E`) |
| EL1 TCB gate | `PASS` (`186` files, `44,662` LOC, `333/335` `unsafe`, `0` `.unwrap()`/`.expect()`/`f32`/`f64`, `0` forbidden symbols) |
| Hardware fault captured | EL0 `DataAbort` at `VA = 0x0000000000000040` (`[Sentinel] SECURITY BREACH: PID 0x0000000000000020 Violation at VA 0x0000000000000040`, `Agent Isolated.`) |
| EL1 kernel survival | **`PANIC=0`** (Core 2 OOB Rescue remained responsive; no reboot) |
| Autonomous recovery | `13:39:40.866` fault trigger -> `PID 33` respawned -> `EGSE-HIL PASS 10,000/10,000` (`avg=3,615 ns`) -> stale UDP `4010` reclaimed -> `UDP 4010 ONLINE` at `13:39:40.958` (**`92 ms`** UART elapsed) |
| Memory reclamation | `13:39:41.258` `[REAPER] PID 32 bellegi geri verildi, bos: 6747388 KB` |
| Post-recovery FlatSat UDP | **`PASS ping=100/100 hk=10/10 wdog=10/10(delta=10) fault_drop=15/15(err_delta=15) tm12_nack=5/5`** (`lost=0`, RTT `min=363 us`, `p50=495 us`, `p95=606 us`, `p99=665 us`, `max=665 us`) |
| UART note | Raw lines `13:39:40.866–.872` show Core 1 exception text interleaved with concurrent Core 2 `network_service` PL011 output (lock-free raw UART print in the fault path). |

## Sprint 6: 3-Minute 4-Worker FlatSat UDP Soak Test & Periodic Loaded WCET

Raw output: [`rpi4_bcm2711_soak_3min.log`](rpi4_bcm2711_soak_3min.log) (clean production RPi4 `avionics` image `kernel8_avionics.img`, `5,767,168` bytes, SHA-256 `E036D0B8507777C6FB2AFEB6F9E8D47B96D9FFC0450C57C33A773B23D5388E2F`, **no** `fault-inject-test` feature).

Four concurrent host UDP workers continuously drove mixed CCSDS/ECSS PUS-C traffic (`TC(17,1)` Ping, `TC(3,25)` Housekeeping every 50th frame, `TC(8,1)` `KickWatchdog` every 100th frame) over Gigabit Ethernet `UDP:4010` for `180.1 s`, while Core 3 executed three full `100,000`-sample synchronous IPC WCET runs at `t = 30 s, 90 s, 150 s`:

| Field | Measured Value (Sprint 6) |
|---|---|
| Duration / concurrent sockets | `180.1 s` / `4` concurrent UDP sockets |
| Frames sent / OK / lost | **`1,390,837` / `1,390,837` / `0`** (`0.0000%` loss) |
| Sustained throughput | **`7,720.6 pps`** (`13,908` HK + `13,907` watchdog kicks) |
| End-to-end UDP RTT (`us`) | `min=82`, `p50=467`, `p95=644`, `p99=931`, `max=11,250` |
| Buddy/Slab RAM (before -> after) | `Used: 148,148 KB -> 148,148 KB`, **`Free: 6,747,468 KB -> 6,747,468 KB` (`delta = 0 KB`)** |
| SoC temperature | `65.6 C -> 66.6 C` (`uptime_end=1,100 s`) |
| Fault audit | `PANIC=0`, `DataAbort=0`, `InstructionAbort=0`, `TOMBSTONE=0`, `[EXC] SYNC=0`, `Denied legacy SendIpc=0` |

### Periodic Core 3 100,000-Sample IPC WCET During `7,720.6 pps` Load

| Run | `min` | `avg` | `p50` | `p95` | `p99` | `p99.9` | `max` | `errors` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `t = 30 s` | `2,002` | `2,247` | `2,265` (`1,510 ns`) | `2,394` | `2,532` (`1,688 ns`) | `2,532` | `8,503` (`5,668 ns`) | `0` |
| `t = 90 s` | `2,022` | `2,247` | `2,264` (`1,509 ns`) | `2,394` | `2,533` (`1,688 ns`) | `2,538` | `7,508` (`5,005 ns`) | `0` |
| `t = 150 s` | `1,960` | `2,247` | `2,265` (`1,510 ns`) | `2,394` | `2,535` (`1,690 ns`) | `2,535` | `7,735` (`5,156 ns`) | `0` |

*(Note: in the raw soak log, the automated regex parser line `[SOAK-RAM-BEFORE/AFTER]` captured `Toplam RAM: 6895616 KB`; the raw `free` command dumps right below it show the exact `Bos RAM` value `6747468 KB` before and after, `delta = 0 KB`.)*

## Known Limitations

- SD card was not initialized (`SDHCI Command Flag Error`); `storage_service` ran on RamFS `/` + CitadelCoW `/data`.
- The 3-minute soak test ran 4 concurrent request-response UDP workers (`7,720.6 pps`, `1,390,837` frames, `0` lost); full 1 Gbps line-rate Ethernet/DMA burst saturation and multi-hour thermal burn-in have not been tested.
- `build.rs` logged `sha=unknown` because the build ran inside a detached git worktree without metadata access.
- Single hardware unit tested (Raspberry Pi 4 Model B). Not certified for flight/safety-critical deployment.
