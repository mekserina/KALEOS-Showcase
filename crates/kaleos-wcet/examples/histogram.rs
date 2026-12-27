// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Replays a deterministic latency profile through `AvionicsWcetTracker` and
//! prints the resulting cycle and nanosecond summary at 1.50 GHz.

use kaleos_wcet::{cycles_to_ns, AvionicsWcetTracker};

const BCM2711_HZ: u64 = 1_500_000_000;

fn main() {
    let mut tracker = AvionicsWcetTracker::avionics();

    for _ in 0..27_352 {
        tracker.record(2_160);
    }
    for _ in 0..69_574 {
        tracker.record(2_265);
    }
    for _ in 0..3_042 {
        tracker.record(2_535);
    }
    for i in 0..30 {
        tracker.record(3_200 + i * 10);
    }
    tracker.record(7_508);
    tracker.record(7_735);

    let s = tracker.summary().expect("samples were recorded");
    println!(
        "samples={} errors={} min={}cyc ({}ns) p50={}cyc ({}ns) p95={}cyc p99={}cyc ({}ns) p99.9={}cyc p99.99={}cyc max={}cyc ({}ns)",
        s.samples,
        s.errors,
        s.min,
        cycles_to_ns(s.min, BCM2711_HZ),
        s.p50,
        cycles_to_ns(s.p50, BCM2711_HZ),
        s.p95,
        s.p99,
        cycles_to_ns(s.p99, BCM2711_HZ),
        s.p99_9,
        s.p99_99,
        s.max,
        cycles_to_ns(s.max, BCM2711_HZ),
    );
}
