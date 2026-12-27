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

These numbers come from the project's own tool, which counts the harnesses in the source code and reads the logs of past runs. The source is closed, so you cannot check them from this repository.

| | Harnesses |
|---|---:|
| In the source code on 27 December 2026 | 314 |
| Verified in a logged run | 138 |
| Failed | 2 |
| Last run ended in a crash | 1 |
| No logged result | 173 |

The logged runs are from 20 and 21 December 2026. The last full run stopped early because the development machine ran out of memory, which is why so many harnesses have no result. Some of them were run separately while a feature was being written; those runs are not counted here.

| Area | Harnesses | Verified | Failed or crashed | No result |
|---|---:|---:|---:|---:|
| CCSDS, ECSS and ground-test protocols | 22 | 22 | 0 | 0 |
| Capabilities, entropy and signatures | 17 | 16 | 1 | 0 |
| Memory, page tables and address spaces | 33 | 9 | 0 | 24 |
| IPC, ring buffers and scheduling | 33 | 11 | 0 | 22 |
| File systems and storage | 33 | 17 | 1 | 15 |
| Network and wireless | 37 | 7 | 0 | 30 |
| GPIO, I2C, SPI, UART and USB input | 38 | 19 | 0 | 19 |
| Sound, camera and graphics | 30 | 19 | 1 | 10 |
| Services, sandboxes and other | 71 | 18 | 0 | 53 |

Open failures:

- `verify_cow_power_loss_recovery_invariant`: an addition can overflow in the model of copy-on-write recovery after a power loss.
- `verify_yuy2_to_argb_clamping_and_no_overflow`: an intermediate colour value can leave the range the harness expects.
- `verify_recursive_revocation_invariants`: passed on 20 December; the run on 21 December crashed before giving a result.

## 3. What These Results Do Not Show

- **The kernel as a whole is not verified.** Each harness checks one property of one function or model. There is no proof that the kernel cannot panic, and no functional correctness proof like the one for seL4.
- **The checks are bounded.** Loops and data structures are explored up to a fixed size. The capability harnesses, for example, use tables of a few slots.
- **Many kernel harnesses check a model.** 34 proof files are marked in the source as abstract design models. They check the design and do not call the production code.
- **Page tables, write-or-execute protection and the lock-free ring buffers have harnesses without a logged result.** They should be treated as tested, not as verified.
- **Hardware, compiler and assembly code are outside the scope of Kani.**

## 4. Correction

Until 27 December 2026 this page reported "279/279" passing proofs and listed harness names that do not exist in the code. Both were wrong and have been removed.

---

<div align="center">
<sub>© 2026 Mekserina Karaosmanoğlu.</sub>
</div>
