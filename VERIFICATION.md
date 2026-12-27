# KaleOS: Verification Status

KaleOS uses the [Kani Rust Verifier](https://github.com/model-checking/kani), a bounded model checker, on selected parts of its code. This page says what has been verified, what has not, and what the results do not cover.

## 1. What You Can Check Yourself

The two crates in this repository contain 20 harnesses. [CI](https://github.com/mekserina/KALEOS-Showcase/actions/workflows/ci.yml) runs all of them on every push, and all 20 pass.

| Crate | Harnesses | What they check |
|---|---:|---|
| [`kaleos-ccsds`](crates/kaleos-ccsds) | 14 | Encoding and decoding round trips for the CCSDS, PUS, cFS and inter-satellite headers and reports; CRC-16 results are deterministic; the TTL always reaches zero; the byte-stream parser and duplicate cache stay in bounds |
| [`kaleos-cap-model`](crates/kaleos-cap-model) | 6 | A child never gains rights its parent lacks; revoking a root leaves no live descendant and does not touch unrelated trees; a reused slot rejects old handles; tampered tokens are rejected; the constant-time comparison gives the right answer |

```bash
cargo install --locked kani-verifier
cargo kani setup
cargo kani --workspace
```

## 2. The Closed Kernel and Services

These numbers come from runs on 27 December 2026 against the source code of that day. The source is closed, so you cannot check them from this repository.

| | Harnesses |
|---|---:|
| In the source code | 310 |
| Verified | 294 |
| Failed with a counterexample | 0 |
| No conclusive result | 16 |

"No conclusive result" means that the proof ran out of the time or memory it was given. It says nothing about the code either way. Two of these harnesses, `verify_deep_hierarchical_revocation` and `verify_lsc_radial_gain_bounds`, had passed on 20 and 21 December.

| Area | Harnesses | Verified | Failed | No conclusive result |
|---|---:|---:|---:|---:|
| CCSDS, ECSS and ground-test protocols | 22 | 22 | 0 | 0 |
| Capabilities, entropy and signatures | 15 | 13 | 0 | 2 |
| Memory, page tables and address spaces | 33 | 33 | 0 | 0 |
| IPC, ring buffers and scheduling | 33 | 30 | 0 | 3 |
| File systems and storage | 33 | 33 | 0 | 0 |
| Network and wireless | 37 | 35 | 0 | 2 |
| GPIO, I2C, SPI, UART and USB input | 38 | 38 | 0 | 0 |
| Sound, camera and graphics | 30 | 29 | 0 | 1 |
| Services, sandboxes and other | 69 | 61 | 0 | 8 |

The first run on 27 December found three failing harnesses and two that did not compile. All five were corrected the same day and pass now:

- `verify_zero_fpu_fixed_point_division` had found a real defect in a design model: when the divisor is the smallest 32-bit integer, the two-digit fraction came out as 100 instead of at most 99. The production code does not use this function.
- `verify_message_queue_inductive_safety` was out of date. Since 20 December the message queue keeps 32 of its 256 slots for system services; the harness still expected the old rule.
- `verify_cow_power_loss_recovery_invariant` set no upper limit for a block number, so an addition could overflow in the model.
- `verify_registry_lookup_logic` and `verify_no_duplicate_pids_allowed` now compile, and they call the real service registry instead of a copy of its logic.

## 3. What These Results Do Not Show

- **The kernel as a whole is not verified.** Each harness checks one property of one function or model. There is no proof that the kernel cannot panic, and no functional correctness proof like the one for seL4.
- **The checks are bounded.** Loops and data structures are explored up to a fixed size. The capability harnesses, for example, use tables of a few slots.
- **Many kernel harnesses check a model.** 34 proof files with 132 of the 310 harnesses are marked in the source as abstract design models. They check the design and do not call the production code. The page table and lock-free channel proofs are mostly of this kind.
- **Some important properties are still open.** Recursive revocation of capabilities, the batch mode of the fast IPC channel, the TCP checksum of the remote desktop and the path isolation of the Linux layer have harnesses without a conclusive result. They should not be treated as verified.
- **Hardware, compiler and assembly code are outside the scope of Kani.**

## 4. Correction

Until 27 December 2026 this page reported "279/279" passing proofs and listed harness names that do not exist in the code. Both were wrong and have been removed.

---

<div align="center">
<sub>© 2026 Mekserina Karaosmanoğlu.</sub>
</div>
