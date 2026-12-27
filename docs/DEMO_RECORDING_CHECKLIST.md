# Raw 3-Minute Hardware Demo Recording Checklist

Format: single continuous take, no background music, no edits or speed-ups. Record the terminal window alongside a phone/camera view of the physical Raspberry Pi 4 Model B board (power LED, Gigabit Ethernet link, UART adapter).

## Pre-Flight

- Verify `target/aarch64-unknown-none/release/kernel8_avionics.img` is staged for TFTP (`5,767,168` bytes / `5.50 MiB`, SHA-256 `12D8DA5863892428613ED4E511192A6B829CE10C74D2AE3444F229385F665311`).
- Verify `uart_blackbox_daemon.py` (`COM58 @ 115200`) and `rpi4_netboot_server.py` (`192.168.137.1:69`) are active.
- Keep this repository (`KALEOS-Showcase`) open in a second terminal tab for the final open-crate verification step.

## Shot Sequence (Target ~1:30–2:45)

### Automated Acts 1–5 (`python scripts/run_avionics_demo.py` in kernel workspace)

Run the turnkey runner (`--pause 2.5` by default for clear on-screen reading, or `--no-pause` for ~45 s fast rehearsal; note `scripts/run_avionics_demo.py` resides in the private kernel workspace alongside the `avionics` build outputs):

- **0:00–0:20 — Act 1: Hardware, Image SHA-256 & TCB Gate**
  - Show the physical RPi4 board (headless UART + Gigabit Ethernet, no HDMI cable).
  - Verify `kernel8_avionics.img` SHA-256 and `[AVIONICS TCB] PASS | files=186 loc=44662 unsafe=333/335 unwrap=0 expect=0 float=0 | forbidden_hits=0`.
- **0:20–1:00 — Act 2: Live OOB Reboot, TFTP Netboot & Boot HIL**
  - Runner triggers `reboot` via Core 2 OOB rescue console (`192.168.137.100:2323`).
  - Show TFTP streaming `5,767,168` bytes in `~2.7 s` (`~2.0 MB/s`).
  - Show live UART milestones: `All 3 Secondary Core(s) successfully booted and ALIVE!`, `[EGSE-HIL] PASS valid=10000/10000 fault_rejected=1000/1000 (err=750 tm12_nack=250) wdog=3000/3000`, idle `[WCET-CSV]`, and `FlatSat UDP Telemetry/Telecommand Link ONLINE on UDP port 4010.`
  - Show port probe: `TCP 5900 (VNC): CLOSED (stripped)` | `TCP 2323 (OOB Rescue): OPEN`.
- **1:00–1:25 — Act 3: Loaded 100k Core 3 IPC WCET under FlatSat UDP Flood**
  - Runner drives a `6.0 s` live CCSDS UDP flood (`UDP:4010`, `~1,580–1,635 pps`, `lost=0`) across Core 2 + Core 1 while re-running the 100,000-sample Core 3 synchronous IPC benchmark (`respawn 15`).
  - Pause on the printed Idle vs Loaded A/B table (`p50`, `p99`, `p99.9`, `max`, `errors=0`) and `[WCET-HIST]`.
- **1:25–1:45 — Act 4: Live Fault-Injection (`kill 32`) & Autonomous Recovery**
  - Runner terminates `egse_service` (PID 32) via OOB rescue.
  - Show kernel supervision auto-respawning `PID 33`, passing `10,000/10,000` HIL, `network_service` reclaiming the stale UDP `4010` socket, `UDP port 4010 ONLINE` (`10–21 ms` UART recovery), `[REAPER]` freeing PID 32's memory, and post-recovery FlatSat UDP `PASS 100/100` (`lost=0`, max RTT `< 1 ms`).
- **1:45–2:00 — Act 5: Zero-Fault Audit & SHA-256 Receipt**
  - Leave `PANIC=0 DataAbort=0 InstructionAbort=0 TOMBSTONE=0 [EXC] SYNC=0 Denied legacy SendIpc=0`, raw UART log SHA-256, and `DEMO PASS (5/5 ACTS VERIFIED)` visible for 3 seconds.

### Second Tab: Open-Crate Verification (~2:00–2:45)

- Switch to the `KALEOS-Showcase` tab and run:
  ```bash
  cargo test --workspace
  cargo clippy --workspace --all-targets -- -D warnings
  python scripts/egse_ground_station.py --self-test
  cargo run -q -p kaleos-wcet --example histogram
  ```
- Leave `61` + `36` + `14` (`111/111`, 0 warnings), the `histogram` output, and `[SELF-TEST] PASS` visible for 3 seconds.

## Post-Recording Note

Attach the exact raw UART log SHA-256 printed in Act 5 and link [`docs/EXTERNAL_REVIEW_GUIDE.md`](EXTERNAL_REVIEW_GUIDE.md) and [`evidence/SUMMARY.md`](../evidence/SUMMARY.md) in the video description. State known limitations honestly: single RPi4 BCM2711 unit, single-host Python FlatSat UDP flood (`~1.6k pps`, not full 1 Gbps line-rate burst saturation), and no formal safety/flight certification.
