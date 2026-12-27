// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Generation-guarded 64-bit capability handles.
//!
//! Packing a 32-bit generation counter in the upper half alongside a 32-bit table
//! slot index in the lower half blocks ABA reuse attacks when a revoked slot is
//! subsequently re-allocated to a different capability.

/// A composite 64-bit capability identifier.
///
/// Layout:
/// - Bits `63..=32`: non-zero generation counter (ABA guard).
/// - Bits `31..=0`: slot index within a capability table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(transparent)]
pub struct Handle(pub u64);

impl Handle {
    /// The canonical null handle (`index = 0`, `generation = 0`).
    pub const NULL: Self = Self(0);

    /// Constructs a handle from a 32-bit slot `index` and 32-bit `generation`.
    #[inline]
    #[must_use]
    pub const fn new(index: u32, generation: u32) -> Self {
        Self(((generation as u64) << 32) | (index as u64))
    }

    /// Returns the lower 32-bit slot index.
    #[inline]
    #[must_use]
    pub const fn index(self) -> u32 {
        (self.0 & 0xFFFF_FFFF) as u32
    }

    /// Returns the upper 32-bit generation counter.
    #[inline]
    #[must_use]
    pub const fn generation(self) -> u32 {
        (self.0 >> 32) as u32
    }

    /// Returns the raw 64-bit representation.
    #[inline]
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Returns `true` if this handle is the null handle (`raw == 0`).
    #[inline]
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }
}
