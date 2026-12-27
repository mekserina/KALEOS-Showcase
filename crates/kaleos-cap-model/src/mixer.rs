// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Pure-Rust SipHash-2-4 capability token mixing and constant-time verification.
//!
//! Each 256-bit authentication tag is computed by running two domain-separated
//! SipHash-2-4-128 evaluations over the first and second 128-bit halves of the
//! 32-byte master key, binding all 256 key bits as well as the full 64-bit
//! [`Handle`], `task_id`, and `cap_type`.

use crate::handle::Handle;

/// Domain-separation constant absorbed into the upper 128-bit half of the tag.
const UPPER_HALF_DOMAIN: u64 = 0x544F_4B45_4E32_0001;

/// Executes one standard SipHash compression/finalization round.
#[inline]
fn sip_round(v0: &mut u64, v1: &mut u64, v2: &mut u64, v3: &mut u64) {
    *v0 = v0.wrapping_add(*v1);
    *v1 = v1.rotate_left(13) ^ *v0;
    *v0 = v0.rotate_left(32);
    *v2 = v2.wrapping_add(*v3);
    *v3 = v3.rotate_left(16) ^ *v2;
    *v0 = v0.wrapping_add(*v3);
    *v3 = v3.rotate_left(21) ^ *v0;
    *v2 = v2.wrapping_add(*v1);
    *v1 = v1.rotate_left(17) ^ *v2;
    *v2 = v2.rotate_left(32);
}

/// Evaluates SipHash-2-4-128 over a fixed slice of message words.
#[inline]
fn siphash_2_4_128(k0: u64, k1: u64, words: &[u64]) -> [u8; 16] {
    let mut v0 = k0 ^ 0x736f_6d65_7073_6575;
    let mut v1 = k1 ^ 0x646f_7261_6e64_6f6d;
    let mut v2 = k0 ^ 0x6c79_6765_6e65_7261;
    let mut v3 = k1 ^ 0x7465_6462_7974_6573;

    for &m in words {
        v3 ^= m;
        sip_round(&mut v0, &mut v1, &mut v2, &mut v3);
        sip_round(&mut v0, &mut v1, &mut v2, &mut v3);
        v0 ^= m;
    }

    // Standard SipHash-2-4-128 finalization sequence (two 64-bit output halves).
    v1 ^= 0xee;
    v2 ^= 0xee;
    for _ in 0..4 {
        sip_round(&mut v0, &mut v1, &mut v2, &mut v3);
    }
    let lo = v0 ^ v1 ^ v2 ^ v3;

    v1 ^= 0xdd;
    for _ in 0..4 {
        sip_round(&mut v0, &mut v1, &mut v2, &mut v3);
    }
    let hi = v0 ^ v1 ^ v2 ^ v3;

    let mut out = [0u8; 16];
    let lo_bytes = lo.to_le_bytes();
    let hi_bytes = hi.to_le_bytes();
    let mut i = 0usize;
    while i < 8 {
        out[i] = lo_bytes[i];
        out[i + 8] = hi_bytes[i];
        i += 1;
    }
    out
}

/// Computes a 32-byte SipHash-2-4 authentication tag binding `key`, `handle`,
/// `task_id`, and `cap_type`.
#[must_use]
pub fn siphash_2_4(key: &[u8; 32], handle: Handle, task_id: u32, cap_type: u32) -> [u8; 32] {
    let k0 = u64::from_le_bytes([
        key[0], key[1], key[2], key[3], key[4], key[5], key[6], key[7],
    ]);
    let k1 = u64::from_le_bytes([
        key[8], key[9], key[10], key[11], key[12], key[13], key[14], key[15],
    ]);
    let k2 = u64::from_le_bytes([
        key[16], key[17], key[18], key[19], key[20], key[21], key[22], key[23],
    ]);
    let k3 = u64::from_le_bytes([
        key[24], key[25], key[26], key[27], key[28], key[29], key[30], key[31],
    ]);

    let m0 = handle.raw();
    let m1 = ((task_id as u64) << 32) | (cap_type as u64);

    let lo = siphash_2_4_128(k0, k1, &[m0, m1]);
    let hi = siphash_2_4_128(k2, k3, &[m0, m1, UPPER_HALF_DOMAIN]);

    let mut out = [0u8; 32];
    let mut i = 0usize;
    while i < 16 {
        out[i] = lo[i];
        out[i + 16] = hi[i];
        i += 1;
    }
    out
}

/// Compares two 32-byte tags in constant time using a branchless XOR accumulator.
#[must_use]
pub const fn constant_time_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff: u8 = 0;
    let mut i: usize = 0;
    while i < 32 {
        diff |= a[i] ^ b[i];
        i += 1;
    }
    diff == 0
}

/// A signed capability token binding a [`Handle`], owning task, and resource type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapabilityToken {
    /// Generation-guarded capability handle.
    pub handle: Handle,
    /// Task identifier authorized to present this token.
    pub task_id: u32,
    /// Capability type identifier bound by the authentication tag.
    pub cap_type: u32,
    /// 256-bit SipHash-2-4 authentication tag.
    pub tag: [u8; 32],
}

impl CapabilityToken {
    /// Mints and signs a new capability token for the given task and resource type.
    #[must_use]
    pub fn mint(master_key: &[u8; 32], handle: Handle, task_id: u32, cap_type: u32) -> Self {
        let tag = siphash_2_4(master_key, handle, task_id, cap_type);
        Self {
            handle,
            task_id,
            cap_type,
            tag,
        }
    }

    /// Verifies that this token carries a valid non-zero-generation tag for the
    /// expected `task_id`, `expected_handle`, and `expected_type`.
    #[must_use]
    pub fn verify(
        &self,
        master_key: &[u8; 32],
        task_id: u32,
        expected_handle: Handle,
        expected_type: u32,
    ) -> bool {
        let expected_tag = siphash_2_4(master_key, expected_handle, task_id, expected_type);
        let tag_ok = constant_time_eq(&self.tag, &expected_tag);
        let handle_diff = self.handle.raw() ^ expected_handle.raw();
        let task_diff = (self.task_id ^ task_id) as u64;
        let type_diff = (self.cap_type ^ expected_type) as u64;
        let fields_ok = (handle_diff | task_diff | type_diff) == 0;
        let valid_gen = expected_handle.generation() != 0;
        tag_ok & fields_ok & valid_gen
    }
}
