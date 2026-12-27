// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Fixed-memory, zero-allocation Worst-Case Execution Time (WCET) tracker.
//!
//! Extracted from the KaleOS `avionics` IPC benchmark pipeline (`ipc_bench`),
//! this crate tracks:
//! - A configurable fixed-bucket latency histogram (`N` upper bounds plus one
//!   overflow bucket for values `>= bounds[N - 1]`).
//! - An exact descending top-`T` tail buffer so high percentiles (`p99.9`,
//!   `p99.99`, and `max`) are never smeared by histogram bucket width.
//! - Monotonic integer-only cycle-to-nanosecond conversion (`cycles_to_ns`).
//!
//! No heap allocation, no floating-point arithmetic, and no `unsafe` code.

#![no_std]
#![forbid(unsafe_code)]

/// Default upper bounds (CPU cycles at 1.50 GHz) used in the KaleOS `avionics`
/// 100,000-sample synchronous IPC WCET benchmark.
///
/// Produces 16 histogram buckets:
/// - `b0`: `< 2,000`
/// - `b1..b14`: `[bounds[i - 1], bounds[i])`
/// - `b15` (overflow): `>= 100,000`
pub const AVIONICS_BOUNDS: [u64; 15] = [
    2_000, 2_200, 2_400, 2_600, 2_800, 3_000, 3_500, 4_000, 5_000, 6_000, 8_000, 10_000, 20_000,
    50_000, 100_000,
];

/// Reference tracker configuration matching the Raspberry Pi 4 `avionics` run:
/// 15 bounds (16 buckets) and an exact top-128 tail array.
pub type AvionicsWcetTracker = WcetTracker<15, 128>;

/// Summary statistics emitted at the end of a WCET measurement window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WcetSummary {
    /// Total valid samples recorded.
    pub samples: u64,
    /// Total rejected or failed operations recorded via [`WcetTracker::record_error`].
    pub errors: u64,
    /// Minimum observed latency.
    pub min: u64,
    /// Arithmetic mean latency (`sum / samples`).
    pub avg: u64,
    /// 50th percentile (median).
    pub p50: u64,
    /// 95th percentile.
    pub p95: u64,
    /// 99th percentile.
    pub p99: u64,
    /// 99.9th percentile (exact when `samples >= 1_000` and `T` covers the rank).
    pub p99_9: u64,
    /// 99.99th percentile (exact when `samples >= 10_000` and `T` covers the rank).
    pub p99_99: u64,
    /// Exact maximum observed latency.
    pub max: u64,
}

/// Fixed-memory WCET histogram and exact top-`T` tail tracker.
///
/// `N` is the number of ascending exclusive upper bounds (`buckets` holds
/// `N` counts plus a separate `overflow` counter for values `>= bounds[N - 1]`).
/// `T` is the size of the descending top-tail array.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WcetTracker<const N: usize, const T: usize> {
    bounds: [u64; N],
    buckets: [u32; N],
    overflow: u32,
    top_tail: [u64; T],
    count: u64,
    errors: u64,
    min_val: u64,
    max_val: u64,
    sum: u128,
}

impl WcetTracker<15, 128> {
    /// Creates a tracker preconfigured with [`AVIONICS_BOUNDS`] and a 128-entry tail.
    #[must_use]
    pub const fn avionics() -> Self {
        Self::new(AVIONICS_BOUNDS)
    }
}

impl<const N: usize, const T: usize> WcetTracker<N, T> {
    /// Creates an empty tracker with the supplied exclusive bucket upper bounds.
    ///
    /// Bounds are expected to be sorted in ascending order for meaningful
    /// bucket placement and percentile interpolation.
    #[must_use]
    pub const fn new(bounds: [u64; N]) -> Self {
        Self {
            bounds,
            buckets: [0; N],
            overflow: 0,
            top_tail: [0; T],
            count: 0,
            errors: 0,
            min_val: u64::MAX,
            max_val: 0,
            sum: 0,
        }
    }

    /// Records a single latency observation in constant stack memory (`O(N + T)`).
    pub fn record(&mut self, value: u64) {
        if self.count == 0 || value < self.min_val {
            self.min_val = value;
        }
        if value > self.max_val {
            self.max_val = value;
        }
        self.count = self.count.saturating_add(1);
        self.sum = self.sum.saturating_add(value as u128);

        let mut placed = false;
        let mut i = 0;
        while i < N {
            if value < self.bounds[i] {
                self.buckets[i] = self.buckets[i].saturating_add(1);
                placed = true;
                break;
            }
            i += 1;
        }
        if !placed {
            self.overflow = self.overflow.saturating_add(1);
        }

        if T > 0 && value > self.top_tail[T - 1] {
            let mut pos = T - 1;
            while pos > 0 && value > self.top_tail[pos - 1] {
                self.top_tail[pos] = self.top_tail[pos - 1];
                pos -= 1;
            }
            self.top_tail[pos] = value;
        }
    }

    /// Increments the error counter without polluting latency buckets.
    pub fn record_error(&mut self) {
        self.errors = self.errors.saturating_add(1);
    }

    /// Number of valid samples recorded.
    #[must_use]
    pub const fn count(&self) -> u64 {
        self.count
    }

    /// Number of errors recorded.
    #[must_use]
    pub const fn errors(&self) -> u64 {
        self.errors
    }

    /// Minimum observed sample, or `None` when no samples have been recorded.
    #[must_use]
    pub const fn min(&self) -> Option<u64> {
        if self.count == 0 {
            None
        } else {
            Some(self.min_val)
        }
    }

    /// Maximum observed sample, or `None` when no samples have been recorded.
    #[must_use]
    pub const fn max(&self) -> Option<u64> {
        if self.count == 0 {
            None
        } else {
            Some(self.max_val)
        }
    }

    /// Arithmetic mean of observed samples, or `None` when empty.
    #[must_use]
    pub fn avg(&self) -> Option<u64> {
        if self.count == 0 {
            None
        } else {
            Some((self.sum / self.count as u128).min(u64::MAX as u128) as u64)
        }
    }

    /// Per-bound histogram counts (`value < bounds[i]`).
    #[must_use]
    pub const fn buckets(&self) -> &[u32; N] {
        &self.buckets
    }

    /// Count of samples greater than or equal to `bounds[N - 1]`.
    #[must_use]
    pub const fn overflow(&self) -> u32 {
        self.overflow
    }

    /// Exact descending top-`T` samples observed so far.
    #[must_use]
    pub const fn top_tail(&self) -> &[u64; T] {
        &self.top_tail
    }

    /// Computes a linearly interpolated percentile from the histogram.
    ///
    /// `permille` is expressed in thousandths (`500` = `p50`, `950` = `p95`,
    /// `990` = `p99`), clamped to `0..=1000`. Returns `0` when empty.
    /// The returned value is always bounded within `[min, max]`.
    #[must_use]
    pub fn histogram_percentile(&self, permille: u16) -> u64 {
        if self.count == 0 {
            return 0;
        }
        let pm = permille.min(1000) as u128;
        let collected = self.count as u128;
        let target_rank = (collected * pm) / 1000;
        let target = target_rank.max(1).min(collected);

        let mut cumulative: u128 = 0;
        let mut b = 0;
        while b < N {
            let count = self.buckets[b] as u128;
            let prev_cum = cumulative;
            cumulative = cumulative.saturating_add(count);
            if cumulative >= target && count > 0 {
                let low_edge = if b == 0 {
                    self.min_val
                } else {
                    self.bounds[b - 1]
                };
                let bound = self.bounds[b].min(self.max_val);
                let lo = low_edge.max(self.min_val).min(bound);
                let span = bound.saturating_sub(lo);
                let offset = target.saturating_sub(prev_cum);
                let interp = ((span as u128 * offset) / count) as u64;
                return lo.saturating_add(interp).clamp(self.min_val, self.max_val);
            }
            b += 1;
        }

        let ov = self.overflow as u128;
        if ov > 0 && N > 0 {
            let lo = self.bounds[N - 1].max(self.min_val).min(self.max_val);
            let span = self.max_val.saturating_sub(lo);
            let offset = target.saturating_sub(cumulative);
            let interp = ((span as u128 * offset) / ov) as u64;
            return lo.saturating_add(interp).clamp(self.min_val, self.max_val);
        }

        self.max_val
    }

    /// Reads an exact high percentile from the top-`T` descending tail buffer.
    ///
    /// For `divisor = 1_000` (`p99.9`), returns `top_tail[(count / 1_000) - 1]`
    /// clamped to `T - 1`, falling back to `max` when fewer than `divisor`
    /// samples were recorded or `T == 0`.
    #[must_use]
    pub fn exact_tail_percentile(&self, divisor: u64) -> u64 {
        if self.count == 0 {
            return 0;
        }
        if T == 0 || divisor == 0 || self.count < divisor {
            return self.max_val;
        }
        let rank = (self.count / divisor).saturating_sub(1);
        let idx = (rank as usize).min(T - 1);
        self.top_tail[idx].clamp(self.min_val, self.max_val)
    }

    /// Produces a monotonic summary (`min <= p50 <= p95 <= p99 <= p99.9 <= p99.99 <= max`),
    /// or `None` when no valid samples were recorded.
    #[must_use]
    pub fn summary(&self) -> Option<WcetSummary> {
        if self.count == 0 {
            return None;
        }
        let min = self.min_val;
        let max = self.max_val;
        let avg = (self.sum / self.count as u128).min(u64::MAX as u128) as u64;
        let p99_99 = self.exact_tail_percentile(10_000).clamp(min, max);
        let p99_9 = self.exact_tail_percentile(1_000).clamp(min, p99_99);
        let p99 = self.histogram_percentile(990).clamp(min, p99_9);
        let p95 = self.histogram_percentile(950).clamp(min, p99);
        let p50 = self.histogram_percentile(500).clamp(min, p95);

        Some(WcetSummary {
            samples: self.count,
            errors: self.errors,
            min,
            avg,
            p50,
            p95,
            p99,
            p99_9,
            p99_99,
            max,
        })
    }
}

/// Converts CPU cycles into integer nanoseconds without floating-point math.
///
/// Returns `0` when `freq_hz == 0` and saturates at `u64::MAX` on overflow.
#[must_use]
pub const fn cycles_to_ns(cycles: u64, freq_hz: u64) -> u64 {
    if freq_hz == 0 || cycles == 0 {
        return 0;
    }
    let secs = cycles / freq_hz;
    let rem = cycles % freq_hz;
    let frac = if rem <= u64::MAX / 1_000_000_000 {
        (rem * 1_000_000_000) / freq_hz
    } else {
        ((rem as u128) * 1_000_000_000u128 / (freq_hz as u128)) as u64
    };
    secs.saturating_mul(1_000_000_000).saturating_add(frac)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_tracker_returns_none() {
        let t = AvionicsWcetTracker::avionics();
        assert_eq!(t.count(), 0);
        assert_eq!(t.errors(), 0);
        assert_eq!(t.min(), None);
        assert_eq!(t.max(), None);
        assert_eq!(t.avg(), None);
        assert_eq!(t.summary(), None);
        assert_eq!(t.histogram_percentile(500), 0);
        assert_eq!(t.exact_tail_percentile(1_000), 0);
    }

    #[test]
    fn single_sample_collapses_all_percentiles() {
        let mut t = AvionicsWcetTracker::avionics();
        t.record(2_150);
        let s = t.summary().unwrap();
        assert_eq!(s.samples, 1);
        assert_eq!(s.min, 2_150);
        assert_eq!(s.avg, 2_150);
        assert_eq!(s.p50, 2_150);
        assert_eq!(s.p95, 2_150);
        assert_eq!(s.p99, 2_150);
        assert_eq!(s.p99_9, 2_150);
        assert_eq!(s.p99_99, 2_150);
        assert_eq!(s.max, 2_150);
    }

    #[test]
    fn error_counter_isolated_from_latency() {
        let mut t = AvionicsWcetTracker::avionics();
        t.record_error();
        t.record_error();
        assert_eq!(t.count(), 0);
        assert_eq!(t.errors(), 2);
        assert_eq!(t.summary(), None);
        t.record(2_100);
        let s = t.summary().unwrap();
        assert_eq!(s.errors, 2);
        assert_eq!(s.samples, 1);
        assert_eq!(s.min, 2_100);
    }

    #[test]
    fn bucket_boundaries_and_overflow_count() {
        let mut t = WcetTracker::<3, 4>::new([100, 200, 300]);
        t.record(99);
        t.record(100);
        t.record(199);
        t.record(200);
        t.record(299);
        t.record(300);
        t.record(999);
        assert_eq!(t.buckets(), &[1, 2, 2]);
        assert_eq!(t.overflow(), 2);
        assert_eq!(t.top_tail(), &[999, 300, 299, 200]);
    }

    #[test]
    fn zero_sample_latency_handled_cleanly() {
        let mut t = AvionicsWcetTracker::avionics();
        t.record(0);
        t.record(0);
        let s = t.summary().unwrap();
        assert_eq!(s.min, 0);
        assert_eq!(s.max, 0);
        assert_eq!(s.avg, 0);
    }

    #[test]
    fn top_tail_stays_descending() {
        let mut t = WcetTracker::<3, 5>::new([10, 20, 30]);
        for v in [15u64, 42, 7, 99, 42, 100, 1, 55, 88, 99] {
            t.record(v);
        }
        assert_eq!(t.top_tail(), &[100, 99, 99, 88, 55]);
        assert_eq!(t.max(), Some(100));
        assert_eq!(t.min(), Some(1));
    }

    #[test]
    fn zero_tail_capacity_still_tracks_min_max() {
        let mut t = WcetTracker::<2, 0>::new([50, 100]);
        t.record(10);
        t.record(250);
        let s = t.summary().unwrap();
        assert_eq!(s.min, 10);
        assert_eq!(s.max, 250);
        assert_eq!(s.p99_9, 250);
        assert_eq!(s.p99_99, 250);
    }

    #[test]
    fn zero_bounds_places_everything_in_overflow() {
        let mut t = WcetTracker::<0, 2>::new([]);
        t.record(50);
        t.record(75);
        assert_eq!(t.overflow(), 2);
        let s = t.summary().unwrap();
        assert_eq!(s.min, 50);
        assert_eq!(s.max, 75);
    }

    #[test]
    fn percentile_clamps_permille_input() {
        let mut t = WcetTracker::<3, 4>::new([100, 200, 300]);
        t.record(50);
        t.record(150);
        t.record(250);
        t.record(350);
        assert_eq!(t.histogram_percentile(0), t.histogram_percentile(1));
        assert_eq!(t.histogram_percentile(5_000), t.histogram_percentile(1_000));
    }

    #[test]
    fn synthetic_100k_distribution_matches_rpi4_bounds() {
        let mut t = AvionicsWcetTracker::avionics();
        for _ in 0..27_000 {
            t.record(2_150);
        }
        for _ in 0..70_000 {
            t.record(2_265);
        }
        for _ in 0..2_980 {
            t.record(2_530);
        }
        for _ in 0..19 {
            t.record(3_400);
        }
        t.record(7_735);

        let s = t.summary().unwrap();
        assert_eq!(s.samples, 100_000);
        assert_eq!(s.min, 2_150);
        assert_eq!(s.max, 7_735);
        assert_eq!(s.p99_99, 3_400);
        assert!(s.min <= s.p50);
        assert!(s.p50 <= s.p95);
        assert!(s.p95 <= s.p99);
        assert!(s.p99 <= s.p99_9);
        assert!(s.p99_9 <= s.p99_99);
        assert!(s.p99_99 <= s.max);
    }

    #[test]
    fn cycles_to_ns_at_1_5_ghz() {
        assert_eq!(cycles_to_ns(0, 1_500_000_000), 0);
        assert_eq!(cycles_to_ns(1_500, 1_500_000_000), 1_000);
        assert_eq!(cycles_to_ns(2_265, 1_500_000_000), 1_510);
        assert_eq!(cycles_to_ns(7_735, 1_500_000_000), 5_156);
    }

    #[test]
    fn cycles_to_ns_zero_freq_and_saturation() {
        assert_eq!(cycles_to_ns(1_000, 0), 0);
        assert_eq!(cycles_to_ns(u64::MAX, 1), u64::MAX);
        assert_eq!(
            cycles_to_ns(u64::MAX, 1_500_000_000),
            (u64::MAX as u128 * 1_000_000_000 / 1_500_000_000) as u64
        );
    }

    #[test]
    fn bucket_sum_plus_overflow_equals_count() {
        let mut t = AvionicsWcetTracker::avionics();
        for v in (0u64..150_000).step_by(37) {
            t.record(v);
        }
        let bucket_sum: u64 =
            t.buckets().iter().map(|&c| c as u64).sum::<u64>() + t.overflow() as u64;
        assert_eq!(bucket_sum, t.count());
    }

    #[test]
    fn exact_tail_falls_back_to_max_below_divisor() {
        let mut t = WcetTracker::<2, 4>::new([100, 200]);
        for v in 1..=50u64 {
            t.record(v);
        }
        assert_eq!(t.exact_tail_percentile(1_000), 50);
        assert_eq!(t.exact_tail_percentile(0), 50);
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_empty_tracker_returns_none() {
        let t = WcetTracker::<3, 3>::new([10, 20, 30]);
        assert_eq!(t.count(), 0);
        assert_eq!(t.min(), None);
        assert_eq!(t.max(), None);
        assert_eq!(t.avg(), None);
        assert_eq!(t.summary(), None);
    }

    #[kani::proof]
    fn proof_record_preserves_min_max_and_bucket_sum() {
        let a: u64 = kani::any();
        let b: u64 = kani::any();
        let c: u64 = kani::any();
        let mut t = WcetTracker::<3, 3>::new([100, 500, 1_000]);
        t.record(a);
        t.record(b);
        t.record(c);

        assert_eq!(t.count(), 3);
        let sum = t.buckets()[0] as u64
            + t.buckets()[1] as u64
            + t.buckets()[2] as u64
            + t.overflow() as u64;
        assert_eq!(sum, 3);
        let min_v = t.min().unwrap();
        let max_v = t.max().unwrap();
        assert!(min_v <= a && min_v <= b && min_v <= c);
        assert!(max_v >= a && max_v >= b && max_v >= c);
    }

    #[kani::proof]
    fn proof_top_tail_tracks_exact_maximum() {
        let a: u64 = kani::any();
        let b: u64 = kani::any();
        let c: u64 = kani::any();
        let d: u64 = kani::any();
        let mut t = WcetTracker::<2, 3>::new([50, 200]);
        t.record(a);
        t.record(b);
        t.record(c);
        t.record(d);

        let tail = t.top_tail();
        assert_eq!(tail[0], t.max().unwrap());
        assert!(tail[0] >= tail[1]);
        assert!(tail[1] >= tail[2]);
    }

    #[kani::proof]
    fn proof_histogram_percentile_bounded_by_min_max() {
        let a: u64 = kani::any();
        let b: u64 = kani::any();
        let pm: u16 = kani::any();
        kani::assume(a <= 1_000 && b <= 1_000);
        let mut t = WcetTracker::<2, 2>::new([100, 500]);
        t.record(a);
        t.record(b);
        let p = t.histogram_percentile(pm);
        assert!(p >= t.min().unwrap());
        assert!(p <= t.max().unwrap());
    }

    #[kani::proof]
    fn proof_summary_monotonicity() {
        let a: u64 = kani::any();
        let b: u64 = kani::any();
        kani::assume(a <= 1_000 && b <= 1_000);
        let mut t = WcetTracker::<2, 2>::new([100, 500]);
        t.record(a);
        t.record(b);
        let s = t.summary().unwrap();
        assert!(s.min <= s.p50);
        assert!(s.p50 <= s.p95);
        assert!(s.p95 <= s.p99);
        assert!(s.p99 <= s.p99_9);
        assert!(s.p99_9 <= s.p99_99);
        assert!(s.p99_99 <= s.max);
    }

    #[kani::proof]
    fn proof_cycles_to_ns_zero_guards_and_error_isolation() {
        let a: u64 = kani::any();
        let freq: u64 = kani::any();
        assert_eq!(cycles_to_ns(a, 0), 0);
        assert_eq!(cycles_to_ns(0, freq), 0);

        let mut t = WcetTracker::<2, 2>::new([100, 500]);
        t.record(a);
        let before = (
            t.count(),
            t.min(),
            t.max(),
            *t.buckets(),
            t.overflow(),
            *t.top_tail(),
        );
        t.record_error();
        assert_eq!(t.errors(), 1);
        assert_eq!(
            (
                t.count(),
                t.min(),
                t.max(),
                *t.buckets(),
                t.overflow(),
                *t.top_tail()
            ),
            before
        );
    }
}
