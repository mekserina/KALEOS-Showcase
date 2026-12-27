# External Technical Review Guide

This guide helps independent systems, Rust, and embedded engineers verify what is published here and identify the weakest technical points quickly.

## 1. Open vs. Closed Scope

- **Published (`Apache-2.0 OR MIT`):**
  - `crates/kaleos-ccsds` — zero-dependency, `#![no_std]`, `#![forbid(unsafe_code)]` CCSDS 133.0-B-1 / CRC-16-CCITT / ASM `0x1ACFFC1D` / ECSS-E-ST-70-41C PUS-C packet engine (61 tests, 14 Kani harnesses).
  - `crates/kaleos-cap-model` — zero-dependency, `#![no_std]`, `#![forbid(unsafe_code)]` reference model of 64-bit generation-guarded `Handle`, SipHash-2-4 capability tokens with constant-time compare, and iterative fixed-capacity LCRS CDT cascading revocation (36 tests, 6 Kani harnesses).
  - `crates/kaleos-wcet` — zero-dependency, `#![no_std]`, `#![forbid(unsafe_code)]` fixed-memory 16-bucket WCET histogram, exact top-128 tail tracker, monotonic summary, and integer `cycles_to_ns` (14 tests, 6 Kani harnesses).
  - `evidence/` — raw, unedited Raspberry Pi 4 (BCM2711) UART and FlatSat UDP captures (`rpi4_bcm2711_avionics_hil.log`, `rpi4_bcm2711_flatsat_udp.log`, `rpi4_bcm2711_loaded_wcet.log`, `rpi4_bcm2711_fault_recovery.log`, `rpi4_bcm2711_el0_data_abort_recovery.log`, `rpi4_bcm2711_soak_3min.log`) and summary metrics (`SUMMARY.md`).
- **Kept closed (for now):** The AArch64 EL1 microkernel and EL0 services while the embedded/avionics profile stabilizes. Measured EL1 `avionics` profile footprint (Sprint 3–6): `186` files, `44,662` production LOC, `333` production `unsafe` blocks, `0` `.unwrap()`/`.expect()`/`f32`/`f64`, `0` `xhci`/`vlinux`/`splash`/`framebuffer` ELF symbols.

## 2. 60-Second Local Reproduction

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo check --workspace --target aarch64-unknown-none
cargo kani --workspace   # optional locally; enforced in CI with continue-on-error: false
```

## 3. Independently Inspect the Raw RPi4 UART Capture

```bash
# Linux / macOS / Git Bash
grep -E 'KALEOS-BUILD|EGSE-HIL|WCET-CSV|WCET-HIST|All 3 Secondary|PANIC|Data Abort|DataAbort|TOMBSTONE|\[EXC\] SYNC' \
  evidence/rpi4_bcm2711_avionics_hil.log
```

```powershell
# Windows PowerShell
Select-String -Path evidence\rpi4_bcm2711_avionics_hil.log `
  -Pattern 'KALEOS-BUILD|EGSE-HIL|WCET-CSV|WCET-HIST|All 3 Secondary|PANIC|Data Abort|DataAbort|TOMBSTONE|\[EXC\] SYNC'
```

Expected highlights:
- `[KALEOS-BUILD] sha=unknown board=rpi4`
- `[EGSE-HIL] PASS valid=10000/10000 fault_rejected=1000/1000 (err=750 tm12_nack=250) wdog=3000/3000`
- `[WCET-CSV] samples=100000,min_cyc=1930,avg_cyc=2138,p50_cyc=2105,p95_cyc=2199,p99_cyc=2324,p999_cyc=2324,p9999_cyc=3325,max_cyc=7732,min_ns=1286,p50_ns=1403,p99_ns=1549,p999_ns=1549,max_ns=5154,errors=0`
- Zero matches for `PANIC`, `Data Abort`, `DataAbort`, `TOMBSTONE`, `[EXC] SYNC`.

## 4. Five Questions for Reviewers

Please tear this apart directly — we want the 3 weakest technical points:

1. **Token mixer & constant-time compare (`crates/kaleos-cap-model/src/mixer.rs`):** Are there subtle key-schedule, domain-separation, or compiler-optimization (non-constant-time codegen) weaknesses in `siphash_2_4` or `constant_time_eq`?
2. **CDT generation wrap & LCRS teardown (`crates/kaleos-cap-model/src/cdt.rs`):** Does `revoke()` handle every edge case of deep/wide LCRS sibling relinking without leaking or detaching live disjoint subtrees? Are the bounded Kani proofs missing an important state transition?
3. **CCSDS / ECSS edge cases (`crates/kaleos-ccsds`):** What wire-format edge cases (fragmentation, grouping flags, secondary header variants, `data_length = 0xFFFF`, `TM(1,2)` error payloads, re-sync after false ASM inside noise) would break under a hostile flight link?
4. **WCET measurement validity (`evidence/SUMMARY.md`):** Beyond running under saturated Ethernet/DMA/timer interrupt load, what measurement flaws or blind spots exist in our 100k `PMCCNTR_EL0` + top-128 tail histogram setup (note `p99` linear interpolation vs exact `p99.9`, idle peer cores, single board)?
5. **TCB reduction priority:** In the closed EL1 `avionics` profile (`333` `unsafe` blocks, `44,616` LOC), what is the single highest-value next cut before seeking any external security audit?
