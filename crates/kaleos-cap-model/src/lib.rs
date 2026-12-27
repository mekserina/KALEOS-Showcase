// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Zero-allocation `#![no_std]` reference model for object-capability security primitives.
//!
//! This crate provides a self-contained, dependency-free, safe-Rust specification of:
//!
//! - [`handle::Handle`]: 64-bit generation-guarded slot handles preventing ABA replay.
//! - [`mixer::CapabilityToken`] and [`mixer::siphash_2_4`]: clean-room SipHash-2-4
//!   capability token signing with branchless constant-time verification.
//! - [`cdt::CdtTable`]: fixed-capacity, pointerless Capability Derivation Tree (CDT)
//!   supporting monotonic rights attenuation and iterative cascading revocation.
//!
//! Formal Kani verification harnesses live in the `proofs` module under `#[cfg(kani)]`.

#![no_std]
#![forbid(unsafe_code)]

pub mod cdt;
pub mod handle;
pub mod mixer;

#[cfg(kani)]
mod proofs;

pub use cdt::{is_subset, rights, CapError, CapNode, CdtTable};
pub use handle::Handle;
pub use mixer::{constant_time_eq, siphash_2_4, CapabilityToken};
