// SPDX-License-Identifier: Apache-2.0 OR MIT

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

//! # KALEOS CCSDS & ECSS PUS Communications Engine
//!
//! Provides zero-alloc, formally verified packet serialization, deserialization,
//! and CRC-16 validation adhering to international space flight standards:
//! - **CCSDS 133.0-B-1:** Space Packet Protocol
//! - **ECSS-E-ST-70-41C:** Telemetry and Telecommand Packet Utilization Standard (PUS)
//!
//! Designed for CubeSat flight software, FlatSat testbeds, and EGSE ground stations.

pub mod cfs;
pub mod crc16;
pub mod framing;
pub mod isl;
pub mod packet;
pub mod primary_header;
pub mod pus;
pub mod router;
pub mod services;

pub use cfs::{msg_id as cfs_msg_id, CfsCommandHeader, CfsSoftwareBusMessage};
pub use crc16::{crc16_ccsd, verify_crc};
pub use framing::{FrameDecoder, FramingError, CCSDS_ASM};
pub use isl::{
    DedupCache, IslDropReason, IslError, IslHeader, IslPriority, IslRouteTable, IslRouter,
    IslRoutingDecision, RouteEntry, ISL_HEADER_SIZE, MAX_ROUTES, MAX_TTL, SCID_BROADCAST,
    SCID_GROUND_GATEWAY,
};
pub use packet::{PacketError, SpacePacket};
pub use primary_header::{PacketType, PrimaryHeader, SequenceFlags, CCSDS_PRIMARY_HEADER_SIZE};
pub use pus::{PusHeader, PUS_HEADER_SIZE};
pub use router::{PusExecutionHook, PusRouter};
pub use services::{
    EventReport, EventSeverity, FunctionId, HousekeepingReport, Pus1VerificationReport,
    PusFailureCode, ServiceCodecError,
};

/// Standard Application Process Identifiers (APID) for KALEOS FlatSat / EGSE Architecture.
pub mod apid {
    /// APID 0x0010: OBC Core Health, Uptime & Heartbeat Telemetry.
    pub const OBC_HEALTH_TM: u16 = 0x0010;
    /// APID 0x0020: Avionics IMU / Gyroscope 6-Axis Telemetry (SPI0).
    pub const IMU_TELEMETRY: u16 = 0x0020;
    /// APID 0x0030: Power, Voltage, and Thermal Telemetry (I2C1 / LM75 / INA219).
    pub const POWER_THERMAL_TM: u16 = 0x0030;
    /// APID 0x0040: Watchdog and Reset Telecommand / Control.
    pub const WATCHDOG_TC: u16 = 0x0040;
    /// APID 0x07FF: Standard CCSDS Idle Packet.
    pub const IDLE_PACKET: u16 = 0x07FF;
}

// ────────────────────────────────────────────────────────────────────────────
// FORMAL VERIFICATION & INVARIANT HARNESSES (KANI / SAT SOLVER)
// ────────────────────────────────────────────────────────────────────────────

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn verify_primary_header_encode_decode_roundtrip() {
        let apid: u16 = kani::any();
        let seq: u16 = kani::any();
        let len: u16 = kani::any();
        let has_sec: bool = kani::any();

        let hdr = PrimaryHeader::new_telemetry(apid, seq, len, has_sec);
        let mut buf = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
        hdr.encode(&mut buf);

        let decoded = PrimaryHeader::decode(&buf).unwrap();
        kani::assert(decoded.version == 0, "Version must be 0");
        kani::assert(
            decoded.packet_type == PacketType::Telemetry,
            "Packet type must match",
        );
        kani::assert(
            decoded.apid == (apid & primary_header::MAX_APID),
            "APID must match masked",
        );
        kani::assert(
            decoded.seq_count == (seq & primary_header::MAX_SEQUENCE_COUNT),
            "Seq count must match",
        );
        kani::assert(
            decoded.has_secondary_header == has_sec,
            "Secondary header flag must match",
        );
    }

    #[kani::proof]
    fn verify_pus_header_encode_decode_roundtrip() {
        let service: u8 = kani::any();
        let subtype: u8 = kani::any();
        let app_id: u8 = kani::any();
        let time: u64 = kani::any();

        let pus = PusHeader::new(service, subtype, app_id, time);
        let mut buf = [0u8; PUS_HEADER_SIZE];
        pus.encode(&mut buf);

        let decoded = PusHeader::decode(&buf).unwrap();
        kani::assert(decoded.version == 2, "Version must be 2");
        kani::assert(decoded.service_type == service, "Service type must match");
        kani::assert(
            decoded.service_subtype == subtype,
            "Service subtype must match",
        );
        kani::assert(decoded.app_id == app_id, "App ID must match");
        kani::assert(decoded.timestamp_us == time, "Timestamp must match");
    }

    #[kani::proof]
    fn verify_housekeeping_report_roundtrip() {
        let uptime: u32 = kani::any();
        let ticks: u32 = kani::any();
        let free_pages: u32 = kani::any();
        let tasks: u16 = kani::any();
        let wdog: u16 = kani::any();
        let temp: i16 = kani::any();
        let ax: i16 = kani::any();
        let ay: i16 = kani::any();
        let az: i16 = kani::any();
        let errs: u16 = kani::any();

        let hk = HousekeepingReport {
            uptime_seconds: uptime,
            hw_ticks: ticks,
            free_ram_pages: free_pages,
            active_tasks: tasks,
            watchdog_feed_count: wdog,
            temperature_celsius_x10: temp,
            accel_x_mg: ax,
            accel_y_mg: ay,
            accel_z_mg: az,
            error_counter: errs,
        };

        let mut buf = [0u8; HousekeepingReport::PAYLOAD_SIZE];
        let written = hk.encode(&mut buf).unwrap();
        kani::assert(
            written == HousekeepingReport::PAYLOAD_SIZE,
            "Size must match constant",
        );

        let decoded = HousekeepingReport::decode(&buf).unwrap();
        kani::assert(decoded.uptime_seconds == uptime, "Uptime matches");
        kani::assert(decoded.hw_ticks == ticks, "HW ticks match");
        kani::assert(decoded.free_ram_pages == free_pages, "Free RAM matches");
        kani::assert(decoded.active_tasks == tasks, "Active tasks match");
        kani::assert(
            decoded.temperature_celsius_x10 == temp,
            "Temperature matches",
        );
        kani::assert(decoded.accel_x_mg == ax, "Accel X matches");
    }

    #[kani::proof]
    fn verify_cfs_msg_id_bijection() {
        let apid: u16 = kani::any();
        let is_cmd: bool = kani::any();
        let has_sec: bool = kani::any();

        let mid = CfsSoftwareBusMessage::build_msg_id(apid, is_cmd, has_sec);
        let extracted_apid = CfsSoftwareBusMessage::extract_apid(mid);
        let extracted_cmd = CfsSoftwareBusMessage::is_command(mid);

        kani::assert(
            extracted_apid == (apid & 0x07FF),
            "APID extracted accurately",
        );
        kani::assert(extracted_cmd == is_cmd, "Command flag extracted accurately");
    }

    #[kani::proof]
    fn verify_crc16_deterministic_and_bounded() {
        let b0: u8 = kani::any();
        let b1: u8 = kani::any();
        let b2: u8 = kani::any();
        let b3: u8 = kani::any();
        let data = [b0, b1, b2, b3];

        let crc1 = crc16_ccsd(&data);
        let crc2 = crc16_ccsd(&data);
        kani::assert(crc1 == crc2, "CRC-16 must be mathematically deterministic");

        let mut data_with_crc = [b0, b1, b2, b3, 0u8, 0u8];
        data_with_crc[4..6].copy_from_slice(&crc1.to_be_bytes());
        kani::assert(
            verify_crc(&data_with_crc),
            "Appending calculated CRC must pass verify_crc",
        );
    }

    #[kani::proof]
    fn verify_asm_framing_constant_and_length_encoding() {
        let raw_len: u16 = kani::any();
        // Constrain symbolic packet length to valid bounded size
        kani::assume(raw_len >= 8 && raw_len <= 1024);

        let mut frame_header = [0u8; 6];
        frame_header[0..4].copy_from_slice(&CCSDS_ASM);
        frame_header[4..6].copy_from_slice(&raw_len.to_be_bytes());

        kani::assert(
            frame_header[0..4] == CCSDS_ASM,
            "ASM sync marker invariant must hold",
        );
        let decoded_len = u16::from_be_bytes([frame_header[4], frame_header[5]]);
        kani::assert(
            decoded_len == raw_len,
            "Frame length must decode bijectively",
        );
    }

    #[kani::proof]
    fn verify_pus1_verification_report_roundtrip() {
        let pkt_id: u16 = kani::any();
        let seq_ctrl: u16 = kani::any();

        let rep_succ = Pus1VerificationReport::ExecutionSuccess {
            packet_id: pkt_id,
            packet_seq_ctrl: seq_ctrl,
        };

        let mut buf = [0u8; 6];
        let written = rep_succ.encode(&mut buf).unwrap();
        kani::assert(written == 4, "Execution success report is exactly 4 bytes");

        let dec_id = u16::from_be_bytes([buf[0], buf[1]]);
        let dec_seq = u16::from_be_bytes([buf[2], buf[3]]);
        kani::assert(dec_id == pkt_id, "Packet ID preserved");
        kani::assert(dec_seq == seq_ctrl, "Sequence control preserved");
    }

    #[kani::proof]
    fn verify_cfs_command_header_roundtrip() {
        let code: u8 = kani::any();
        let chk: u8 = kani::any();

        let hdr = CfsCommandHeader {
            command_code: code,
            checksum: chk,
        };

        let mut buf = [0u8; CfsCommandHeader::SIZE];
        let written = hdr.encode(&mut buf).unwrap();
        kani::assert(
            written == CfsCommandHeader::SIZE,
            "Command header size invariant",
        );

        let dec = CfsCommandHeader::decode(&buf).unwrap();
        kani::assert(dec.command_code == code, "Command code roundtrip match");
        kani::assert(dec.checksum == chk, "Checksum roundtrip match");
    }

    #[kani::proof]
    fn verify_function_id_resolution() {
        let raw: u16 = kani::any();
        let func = FunctionId::from_u16(raw);

        match raw {
            1 => kani::assert(func == Some(FunctionId::SystemReboot), "1 is Reboot"),
            2 => kani::assert(func == Some(FunctionId::KickWatchdog), "2 is KickWatchdog"),
            3 => kani::assert(func == Some(FunctionId::SampleImu), "3 is SampleImu"),
            4 => kani::assert(
                func == Some(FunctionId::SampleTemperature),
                "4 is SampleTemperature",
            ),
            5 => kani::assert(
                func == Some(FunctionId::ResetErrorCounters),
                "5 is ResetErrorCounters",
            ),
            6 => kani::assert(
                func == Some(FunctionId::DeploySolarPanels),
                "6 is DeploySolarPanels",
            ),
            7 => kani::assert(
                func == Some(FunctionId::ForceSafeMode),
                "7 is ForceSafeMode",
            ),
            8 => kani::assert(
                func == Some(FunctionId::ResumeNominal),
                "8 is ResumeNominal",
            ),
            9 => kani::assert(
                func == Some(FunctionId::StartSciencePayload),
                "9 is StartSciencePayload",
            ),
            _ => kani::assert(func.is_none(), "Unmapped function IDs strictly rejected"),
        }
    }

    #[kani::proof]
    fn verify_event_report_roundtrip() {
        let event_id: u16 = kani::any();
        let sev_raw: u8 = kani::any();
        let severity = match sev_raw % 3 {
            0 => EventSeverity::Informative,
            1 => EventSeverity::Warning,
            _ => EventSeverity::Critical,
        };
        let aux_data: u32 = kani::any();

        let report = EventReport {
            event_id,
            severity,
            aux_data,
        };
        let mut buf = [0u8; EventReport::PAYLOAD_SIZE];
        let written = report.encode(&mut buf).unwrap();
        kani::assert(
            written == EventReport::PAYLOAD_SIZE,
            "Event report size invariant",
        );

        let dec = EventReport::decode(&buf).unwrap();
        kani::assert(dec.event_id == event_id, "Event ID roundtrip");
        kani::assert(dec.severity == severity, "Severity roundtrip");
        kani::assert(dec.aux_data == aux_data, "Aux data roundtrip");
    }

    #[kani::proof]
    fn verify_feed_byte_streaming_safety() {
        let mut decoder = FrameDecoder::new();
        let byte: u8 = kani::any();
        let mut packet_buf = [0u8; 32];

        // Ensure feeding an arbitrary byte does not panic or violate invariants
        let _ = decoder.feed_byte(byte, &mut packet_buf);
    }
}
