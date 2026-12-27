# Raw 3-Minute Hardware Demo Recording Checklist

Format: single continuous take, no background music, no edits or speed-ups. Record the terminal window alongside a phone/camera view of the physical Raspberry Pi 4 Model B board (power LED, Ethernet link, UART adapter).

## Pre-Flight

- Verify `target/aarch64-unknown-none/release/kernel8_avionics.img` is staged for TFTP (`5,881,856` bytes, SHA-256 `B90D948F5169A33A1115EDC83F63160DC8D88D86E880CE5BD5AB423C491E9BBC`).
- Verify `uart_blackbox_daemon.py` (`COM58 @ 115200`) and `rpi4_netboot_server.py` (`192.168.137.1:69`) are active.
- Clear the terminal screen and keep `showcase/kaleos-avionics-open` ready in a second tab.

## Shot Sequence (Target ~2:45–3:00)

- **0:00–0:45 — Hardware & TCB Gate**
  - Show the physical RPi4 board (no HDMI cable needed; headless UART + Ethernet).
  - Run `python scripts/check_avionics_tcb.py --board rpi4 --elf target/aarch64-unknown-none/release/kernel_rpi4_avionics --skip-check`.
  - Leave `[AVIONICS TCB] PASS | files=186 loc=44616 unsafe=333/335 unwrap=0 expect=0 float=0 | forbidden_hits=0` visible for 3 seconds.
- **0:45–1:45 — Live Reboot, Netboot & EGSE HIL**
  - Trigger reboot via Core 2 OOB rescue console (`192.168.137.100:2323`, send `reboot`).
  - Show `netboot.log` streaming `5,881,856 bytes` in `~2.7 s` (`~2.1 MB/s`).
  - Show live UART output lines: `[KALEOS-BUILD]`, `All 3 Secondary Core(s) successfully booted and ALIVE!`, `[EgseService] ... ONLINE (PID 32)`, `[EGSE-HIL] PASS valid=10000/10000 fault_rejected=1000/1000 (err=750 tm12_nack=250) wdog=3000/3000`.
- **1:45–2:45 — 100k WCET Histogram & Open Crate Checks**
  - Show `[WCET-CSV]` and `[WCET-HIST]` lines (`errors=0`, `p50=2105 cyc`, `p99=2324 cyc`, `p99.9=2324 cyc`, `max=7732 cyc`).
  - Switch to `showcase/kaleos-avionics-open` tab and run `cargo test --workspace` + `cargo clippy --workspace --all-targets -- -D warnings`.
  - Leave `36 passed` + `6 passed` + `55 passed` (`97/97`, 0 warnings) on screen for 3 seconds.

## Post-Recording Note

Attach the exact raw UART log SHA-256 and link `docs/EXTERNAL_REVIEW_GUIDE.md` in the video description. State known limitations honestly (headless RPi4 only, light peer-core load during WCET run, not certified).
