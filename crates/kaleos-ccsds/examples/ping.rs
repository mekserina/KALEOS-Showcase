// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A ground station pings a satellite over a noisy byte stream.
//!
//! Run with `cargo run -p kaleos-ccsds --example ping`.

use kaleos_ccsds::{
    FrameDecoder, FunctionId, HousekeepingReport, PusExecutionHook, PusFailureCode, PusHeader,
    PusRouter, SpacePacket,
};

const APID: u16 = 0x0030;

/// The on-board side: answers questions the router cannot answer by itself.
struct Satellite {
    uptime_us: u64,
}

impl PusExecutionHook for Satellite {
    fn get_housekeeping(&mut self) -> HousekeepingReport {
        HousekeepingReport {
            uptime_seconds: (self.uptime_us / 1_000_000) as u32,
            hw_ticks: 0,
            free_ram_pages: 4096,
            active_tasks: 12,
            watchdog_feed_count: 0,
            temperature_celsius_x10: 415,
            accel_x_mg: 0,
            accel_y_mg: 0,
            accel_z_mg: 1000,
            error_counter: 0,
        }
    }

    fn execute_function(&mut self, _func: FunctionId) -> Result<(), PusFailureCode> {
        Ok(())
    }

    fn current_time_us(&self) -> u64 {
        self.uptime_us
    }
}

fn main() {
    // Ground: build telecommand TC(17,1), "are you alive?", and frame it.
    let ping = SpacePacket::new_telecommand(APID, 7, Some(PusHeader::new(17, 1, 1, 0)), &[])
        .expect("an empty ping always fits in a packet");
    let mut frame = [0u8; 128];
    let frame_len = FrameDecoder::encode_frame(&ping, &mut frame).expect("buffer is large enough");
    println!("ground    sends TC(17,1), {frame_len} bytes framed");

    // Link: a few bytes of noise arrive before the frame.
    let noise = [0x00, 0x1A, 0xCF, 0x42];
    let stream = noise.iter().chain(&frame[..frame_len]);

    // Satellite: find the frame in the byte stream and answer it.
    let mut decoder = FrameDecoder::new();
    let mut packet = [0u8; 128];
    let mut router = PusRouter::new(APID);
    let mut satellite = Satellite {
        uptime_us: 86_400_000_000,
    };
    let mut reply = [0u8; 128];

    for &byte in stream {
        let Some(result) = decoder.feed_byte(byte, &mut packet) else {
            continue;
        };
        let len = result.expect("the frame is intact");
        println!("satellite found a packet of {len} bytes after the noise");

        let n = router
            .dispatch(&packet[..len], &mut satellite, &mut reply)
            .expect("the ping is valid");
        let answer = SpacePacket::decode(&reply[..n]).expect("the router writes valid packets");
        let pus = answer.pus_header.expect("telemetry carries a PUS header");
        println!(
            "ground    receives TM({},{}) from APID {:#06x}",
            pus.service_type, pus.service_subtype, answer.header.apid
        );

        // The same command with one flipped bit is refused.
        packet[len - 1] ^= 1;
        let refused = router.dispatch(&packet[..len], &mut satellite, &mut reply);
        println!("satellite refuses the corrupted copy: {refused:?}");
    }
}
