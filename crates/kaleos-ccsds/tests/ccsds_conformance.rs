// SPDX-License-Identifier: Apache-2.0 OR MIT
//! Conformance and boundary tests for `kaleos-ccsds`.

use kaleos_ccsds::apid;
use kaleos_ccsds::cfs::{CfsCommandHeader, CfsSoftwareBusMessage};
use kaleos_ccsds::cfs_msg_id;
use kaleos_ccsds::crc16::{crc16_ccsd, crc16_update, verify_crc, CRC16_CCSDS_INIT};
use kaleos_ccsds::framing::{FrameDecoder, FramingError, CCSDS_ASM};
use kaleos_ccsds::isl::{
    IslDropReason, IslError, IslHeader, IslPriority, IslRouteTable, IslRouter, IslRoutingDecision,
    ISL_HEADER_SIZE, MAX_ROUTES, MAX_TTL, SCID_BROADCAST, SCID_GROUND_GATEWAY,
};
use kaleos_ccsds::packet::{PacketError, SpacePacket};
use kaleos_ccsds::primary_header::{
    PacketType, PrimaryHeader, SequenceFlags, CCSDS_PRIMARY_HEADER_SIZE, MAX_APID,
    MAX_SEQUENCE_COUNT,
};
use kaleos_ccsds::pus::{services, subtypes, PusHeader, PUS_HEADER_SIZE};
use kaleos_ccsds::router::{PusExecutionHook, PusRouter};
use kaleos_ccsds::services::{
    EventReport, EventSeverity, FunctionId, HousekeepingReport, Pus1VerificationReport,
    PusFailureCode, ServiceCodecError,
};

struct TestFlightHook {
    hk: HousekeepingReport,
    time_us: u64,
    last_func: Option<FunctionId>,
    fail_with: Option<PusFailureCode>,
    exec_count: u32,
}

impl TestFlightHook {
    fn new(time_us: u64) -> Self {
        Self {
            hk: HousekeepingReport {
                uptime_seconds: 3600,
                hw_ticks: 1_000_000,
                free_ram_pages: 512,
                active_tasks: 10,
                watchdog_feed_count: 42,
                temperature_celsius_x10: 425,
                accel_x_mg: 10,
                accel_y_mg: -10,
                accel_z_mg: 1000,
                error_counter: 0,
            },
            time_us,
            last_func: None,
            fail_with: None,
            exec_count: 0,
        }
    }
}

impl PusExecutionHook for TestFlightHook {
    fn get_housekeeping(&mut self) -> HousekeepingReport {
        self.hk
    }

    fn execute_function(&mut self, func: FunctionId) -> Result<(), PusFailureCode> {
        self.last_func = Some(func);
        self.exec_count += 1;
        if let Some(code) = self.fail_with {
            Err(code)
        } else {
            Ok(())
        }
    }

    fn current_time_us(&self) -> u64 {
        self.time_us
    }
}

fn build_tc(
    apid: u16,
    seq: u16,
    service: u8,
    subtype: u8,
    app_id: u8,
    payload: &[u8],
    out: &mut [u8],
) -> usize {
    let pus = PusHeader::new(service, subtype, app_id, 123_456);
    let tc = SpacePacket::new_telecommand(apid, seq, Some(pus), payload).unwrap();
    tc.serialize(out).unwrap()
}

// ────────────────────────────────────────────────────────────────────────────
// 1. CCSDS 133.0-B-1 PRIMARY HEADER BOUNDARY TESTS
// ────────────────────────────────────────────────────────────────────────────

#[test]
fn test_primary_header_apid_min_and_max() {
    for &apid_val in &[0u16, 1, 0x0010, 0x03FF, MAX_APID] {
        let hdr = PrimaryHeader::new_telemetry(apid_val, 0, 8, false);
        let mut buf = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
        hdr.encode(&mut buf);
        let dec = PrimaryHeader::decode(&buf).unwrap();
        assert_eq!(dec.apid, apid_val);
    }
}

#[test]
fn test_primary_header_apid_masks_upper_bits() {
    let hdr = PrimaryHeader::new_telecommand(0xFFFF, 1, 8, true);
    assert_eq!(hdr.apid, MAX_APID);
    let mut buf = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
    hdr.encode(&mut buf);
    let dec = PrimaryHeader::decode(&buf).unwrap();
    assert_eq!(dec.apid, MAX_APID);
    assert_eq!(dec.version, 0);
    assert_eq!(dec.packet_type, PacketType::Telecommand);
    assert!(dec.has_secondary_header);
}

#[test]
fn test_primary_header_seq_min_and_max() {
    for &seq in &[0u16, 1, 0x1FFF, MAX_SEQUENCE_COUNT] {
        let hdr = PrimaryHeader::new_telemetry(apid::OBC_HEALTH_TM, seq, 16, true);
        let mut buf = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
        hdr.encode(&mut buf);
        let dec = PrimaryHeader::decode(&buf).unwrap();
        assert_eq!(dec.seq_count, seq);
    }
}

#[test]
fn test_primary_header_seq_masks_upper_bits() {
    let hdr = PrimaryHeader::new_telemetry(apid::OBC_HEALTH_TM, 0xFFFF, 16, false);
    assert_eq!(hdr.seq_count, MAX_SEQUENCE_COUNT);
    let mut buf = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
    hdr.encode(&mut buf);
    let dec = PrimaryHeader::decode(&buf).unwrap();
    assert_eq!(dec.seq_count, MAX_SEQUENCE_COUNT);
    assert_eq!(dec.seq_flags, SequenceFlags::Unsegmented);
}

#[test]
fn test_primary_header_packet_types_and_secondary_flag() {
    for &is_tc in &[false, true] {
        for &has_sec in &[false, true] {
            let hdr = if is_tc {
                PrimaryHeader::new_telecommand(0x0123, 77, 12, has_sec)
            } else {
                PrimaryHeader::new_telemetry(0x0123, 77, 12, has_sec)
            };
            let mut buf = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
            hdr.encode(&mut buf);
            let dec = PrimaryHeader::decode(&buf).unwrap();
            let expected_type = if is_tc {
                PacketType::Telecommand
            } else {
                PacketType::Telemetry
            };
            assert_eq!(dec.packet_type, expected_type);
            assert_eq!(dec.has_secondary_header, has_sec);
            assert_eq!(dec.data_length, 11);
            assert_eq!(dec.total_packet_size(), CCSDS_PRIMARY_HEADER_SIZE + 12);
        }
    }
}

#[test]
fn test_primary_header_sequence_flags_all_variants() {
    for (raw, expected) in [
        (0b00u8, SequenceFlags::ContinuationSegment),
        (0b01u8, SequenceFlags::FirstSegment),
        (0b10u8, SequenceFlags::LastSegment),
        (0b11u8, SequenceFlags::Unsegmented),
    ] {
        assert_eq!(SequenceFlags::from_raw(raw), expected);
        let mut hdr = PrimaryHeader::new_telemetry(0x0042, 0x0555, 4, false);
        hdr.seq_flags = expected;
        let mut buf = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
        hdr.encode(&mut buf);
        let dec = PrimaryHeader::decode(&buf).unwrap();
        assert_eq!(dec.seq_flags, expected);
        assert_eq!(dec.seq_count, 0x0555);
    }
}

#[test]
fn test_primary_header_truncated_buffers_rejected() {
    for len in 0..CCSDS_PRIMARY_HEADER_SIZE {
        let buf = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
        assert!(PrimaryHeader::decode(&buf[..len]).is_err());
    }
}

#[test]
fn test_primary_header_invalid_version_bits_rejected() {
    for version in 1u8..=7u8 {
        let mut buf = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
        buf[0] = version << 5;
        let err = PrimaryHeader::decode(&buf).unwrap_err();
        assert!(err.contains("Version"));
    }
}

#[test]
fn test_space_packet_min_payload_roundtrip() {
    let pkt = SpacePacket::new_telemetry(0, 0, None, &[]).unwrap();
    assert_eq!(pkt.total_length(), CCSDS_PRIMARY_HEADER_SIZE + 2);

    let mut buf = [0u8; 8];
    let written = pkt.serialize(&mut buf).unwrap();
    assert_eq!(written, 8);

    let parsed = SpacePacket::parse(&buf[..written]).unwrap();
    assert_eq!(parsed.header.apid, 0);
    assert_eq!(parsed.header.seq_count, 0);
    assert!(parsed.pus_header.is_none());
    assert!(parsed.payload.is_empty());
}

#[test]
fn test_space_packet_max_payload_roundtrip() {
    let max_payload = std::vec![0xA5u8; 65534];
    let pkt = SpacePacket::new_telemetry(MAX_APID, MAX_SEQUENCE_COUNT, None, &max_payload).unwrap();
    assert_eq!(pkt.header.data_length, u16::MAX);
    assert_eq!(pkt.total_length(), 65542);

    let mut buf = std::vec![0u8; 65542];
    let written = pkt.serialize(&mut buf).unwrap();
    assert_eq!(written, 65542);

    let parsed = SpacePacket::parse(&buf[..written]).unwrap();
    assert_eq!(parsed.header.apid, MAX_APID);
    assert_eq!(parsed.header.seq_count, MAX_SEQUENCE_COUNT);
    assert_eq!(parsed.payload.len(), 65534);
    assert_eq!(parsed.payload, max_payload.as_slice());
}

#[test]
fn test_space_packet_oversized_payload_rejected() {
    let too_big = std::vec![0u8; 65535];
    assert!(SpacePacket::new_telemetry(1, 0, None, &too_big).is_err());
    assert!(SpacePacket::new_telecommand(1, 0, None, &too_big).is_err());

    let pus = PusHeader::new(17, 1, 1, 0);
    let too_big_with_pus = std::vec![0u8; 65534 - PUS_HEADER_SIZE + 1];
    assert!(SpacePacket::new_telemetry(1, 0, Some(pus), &too_big_with_pus).is_err());
}

#[test]
fn test_space_packet_truncated_and_incomplete_rejected() {
    let pkt = SpacePacket::new_telecommand(apid::WATCHDOG_TC, 3, None, b"PAYLOAD").unwrap();
    let mut buf = [0u8; 32];
    let len = pkt.serialize(&mut buf).unwrap();

    for short in 0..len {
        assert!(SpacePacket::parse(&buf[..short]).is_err());
    }
}

#[test]
fn test_space_packet_serialize_buffer_too_small() {
    let pkt = SpacePacket::new_telemetry(apid::OBC_HEALTH_TM, 1, None, b"HELLO").unwrap();
    let mut small = [0u8; 12];
    assert!(pkt.serialize(&mut small).is_err());
}

#[test]
fn test_space_packet_short_data_field_with_sec_header_flag() {
    let hdr = PrimaryHeader::new_telemetry(1, 1, 4, true); // 4 bytes cannot hold 12B PUS + 2B CRC
    let mut buf = [0u8; 10];
    let mut hdr_bytes = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
    hdr.encode(&mut hdr_bytes);
    buf[..6].copy_from_slice(&hdr_bytes);
    let crc = crc16_ccsd(&buf[..8]);
    buf[8..10].copy_from_slice(&crc.to_be_bytes());
    let err = SpacePacket::parse(&buf).unwrap_err();
    assert!(err.contains("PUS secondary header"));
}

#[test]
fn test_packet_error_from_str_mapping() {
    assert_eq!(PacketError::from("CRC-16 failed"), PacketError::CrcMismatch);
    assert_eq!(
        PacketError::from("Buffer too small"),
        PacketError::BufferTooSmall
    );
    assert_eq!(
        PacketError::from("Length exceeds limit"),
        PacketError::LengthExceeded
    );
    assert_eq!(
        PacketError::from("Something else"),
        PacketError::InvalidPacket
    );
}

// ────────────────────────────────────────────────────────────────────────────
// 2. CRC-16-CCITT CONFORMANCE TESTS
// ────────────────────────────────────────────────────────────────────────────

#[test]
fn test_crc16_standard_vector_123456789() {
    assert_eq!(crc16_ccsd(b"123456789"), 0x29B1);
}

#[test]
fn test_crc16_empty_input() {
    assert_eq!(crc16_ccsd(b""), CRC16_CCSDS_INIT);
    assert_eq!(crc16_ccsd(b""), 0xFFFF);
}

#[test]
fn test_crc16_incremental_update_matches_single_pass() {
    let full = b"123456789";
    let part1 = crc16_update(CRC16_CCSDS_INIT, &full[..4]);
    let part2 = crc16_update(part1, &full[4..7]);
    let part3 = crc16_update(part2, &full[7..]);
    assert_eq!(part3, crc16_ccsd(full));
    assert_eq!(part3, 0x29B1);
}

#[test]
fn test_crc16_verify_too_short_inputs() {
    assert!(!verify_crc(&[]));
    assert!(!verify_crc(&[0xFF]));
}

#[test]
fn test_crc16_verify_empty_payload_with_valid_crc() {
    let crc = crc16_ccsd(&[]);
    let frame = crc.to_be_bytes();
    assert!(verify_crc(&frame));
    assert!(!verify_crc(&[frame[0] ^ 0x01, frame[1]]));
}

#[test]
fn test_crc16_single_bit_flips_every_byte_position() {
    let payload = b"ECSS-E-ST-70-41C-CCSDS-133.0-B-1";
    let crc = crc16_ccsd(payload);
    let mut frame = [0u8; 34];
    frame[..payload.len()].copy_from_slice(payload);
    frame[payload.len()..payload.len() + 2].copy_from_slice(&crc.to_be_bytes());
    assert!(verify_crc(&frame));

    for byte_idx in 0..frame.len() {
        for bit in 0..8 {
            let mut corrupted = frame;
            corrupted[byte_idx] ^= 1u8 << bit;
            assert!(
                !verify_crc(&corrupted),
                "undetected single-bit flip at byte {byte_idx}, bit {bit}"
            );
        }
    }
}

#[test]
fn test_crc16_double_bit_flips_detected() {
    let payload = b"KALEOS_CRC_DOUBLE_BIT_TEST";
    let crc = crc16_ccsd(payload);
    let mut frame = [0u8; 28];
    frame[..payload.len()].copy_from_slice(payload);
    frame[payload.len()..payload.len() + 2].copy_from_slice(&crc.to_be_bytes());
    assert!(verify_crc(&frame));

    let total_bits = frame.len() * 8;
    for b1 in 0..total_bits {
        for b2 in (b1 + 1)..total_bits {
            let mut corrupted = frame;
            corrupted[b1 / 8] ^= 1u8 << (b1 % 8);
            corrupted[b2 / 8] ^= 1u8 << (b2 % 8);
            assert!(
                !verify_crc(&corrupted),
                "undetected double-bit flip at bits ({b1}, {b2})"
            );
        }
    }
}

// ────────────────────────────────────────────────────────────────────────────
// 3. ASM 0x1ACFFC1D FRAMING TESTS
// ────────────────────────────────────────────────────────────────────────────

#[test]
fn test_asm_constant_matches_ccsds_131_0_b_4() {
    assert_eq!(CCSDS_ASM, [0x1A, 0xCF, 0xFC, 0x1D]);
    assert_eq!(u32::from_be_bytes(CCSDS_ASM), 0x1ACF_FC1D);
}

#[test]
fn test_framing_leading_noise_bytes() {
    let pkt = SpacePacket::new_telemetry(apid::OBC_HEALTH_TM, 11, None, b"NOISE_OK").unwrap();
    let mut frame = [0u8; 64];
    let frame_len = FrameDecoder::encode_frame(&pkt, &mut frame).unwrap();

    let mut stream = [0u8; 128];
    for (i, slot) in stream[..19].iter_mut().enumerate() {
        *slot = (i as u8).wrapping_mul(0x37);
    }
    stream[19..19 + frame_len].copy_from_slice(&frame[..frame_len]);

    let (decoded, consumed) = FrameDecoder::decode_frame(&stream[..19 + frame_len]).unwrap();
    assert_eq!(consumed, 19 + frame_len);
    assert_eq!(decoded.header.apid, apid::OBC_HEALTH_TM);
    assert_eq!(decoded.header.seq_count, 11);
    assert_eq!(decoded.payload, b"NOISE_OK");
}

#[test]
fn test_framing_partial_asm_prefix_before_real_frame() {
    let pkt = SpacePacket::new_telecommand(apid::WATCHDOG_TC, 2, None, b"SYNC").unwrap();
    let mut frame = [0u8; 64];
    let frame_len = FrameDecoder::encode_frame(&pkt, &mut frame).unwrap();

    // Prepend 1-, 2-, and 3-byte partial ASM prefixes right before the true frame.
    let prefix = [0x1A, 0x1A, 0xCF, 0x1A, 0xCF, 0xFC];
    let mut stream = [0u8; 128];
    stream[..prefix.len()].copy_from_slice(&prefix);
    stream[prefix.len()..prefix.len() + frame_len].copy_from_slice(&frame[..frame_len]);

    let mut decoder = FrameDecoder::default();
    let mut pkt_buf = [0u8; 64];
    let mut extracted = None;
    for &b in &stream[..prefix.len() + frame_len] {
        if let Some(res) = decoder.feed_byte(b, &mut pkt_buf) {
            extracted = Some(res.unwrap());
        }
    }
    let plen = extracted.unwrap();
    let decoded = SpacePacket::decode(&pkt_buf[..plen]).unwrap();
    assert_eq!(decoded.payload, b"SYNC");
}

#[test]
fn test_framing_partial_asm_only_returns_missing_or_short() {
    let stream = [
        0x1A, 0xCF, 0xFC, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    assert_eq!(
        FrameDecoder::decode_frame(&stream),
        Err(FramingError::SyncMarkerMissing)
    );
    assert_eq!(
        FrameDecoder::decode_frame(&[0x1A, 0xCF, 0xFC]),
        Err(FramingError::BufferTooSmall)
    );
}

#[test]
fn test_framing_truncated_frame_rejected() {
    let pkt = SpacePacket::new_telemetry(apid::IMU_TELEMETRY, 5, None, b"IMU_DATA_123").unwrap();
    let mut frame = [0u8; 64];
    let frame_len = FrameDecoder::encode_frame(&pkt, &mut frame).unwrap();

    assert_eq!(
        FrameDecoder::decode_frame(&frame[..frame_len - 1]),
        Err(FramingError::BufferTooSmall)
    );
    assert_eq!(
        FrameDecoder::decode_frame(&frame[..6]),
        Err(FramingError::BufferTooSmall)
    );
}

#[test]
fn test_framing_corrupted_crc_rejected() {
    let pkt = SpacePacket::new_telemetry(apid::POWER_THERMAL_TM, 9, None, b"TEMP=250").unwrap();
    let mut frame = [0u8; 64];
    let frame_len = FrameDecoder::encode_frame(&pkt, &mut frame).unwrap();

    frame[frame_len - 1] ^= 0x80;
    assert_eq!(
        FrameDecoder::decode_frame(&frame[..frame_len]),
        Err(FramingError::PacketError)
    );
}

#[test]
fn test_framing_back_to_back_multi_frame_streaming_decode() {
    let payloads: [&[u8]; 3] = [b"FRAME_ONE", b"FRAME_TWO_LONGER", b"THREE"];
    let mut stream = [0u8; 256];
    let mut write_off = 0;

    for (idx, payload) in payloads.iter().enumerate() {
        let pkt =
            SpacePacket::new_telemetry(apid::OBC_HEALTH_TM, idx as u16, None, payload).unwrap();
        let n = FrameDecoder::encode_frame(&pkt, &mut stream[write_off..]).unwrap();
        write_off += n;
        if idx == 0 {
            stream[write_off..write_off + 3].copy_from_slice(&[0xFF, 0x00, 0xAA]);
            write_off += 3;
        }
    }

    let mut decoder = FrameDecoder::new();
    let mut pkt_buf = [0u8; 64];
    let mut count = 0usize;

    for &b in &stream[..write_off] {
        if let Some(res) = decoder.feed_byte(b, &mut pkt_buf) {
            let plen = res.unwrap();
            let decoded = SpacePacket::decode(&pkt_buf[..plen]).unwrap();
            assert_eq!(decoded.header.seq_count, count as u16);
            assert_eq!(decoded.payload, payloads[count]);
            count += 1;
        }
    }
    assert_eq!(count, 3);
}

#[test]
fn test_framing_output_buffer_too_small() {
    let pkt = SpacePacket::new_telemetry(apid::OBC_HEALTH_TM, 0, None, b"0123456789").unwrap();
    let mut frame = [0u8; 64];
    let frame_len = FrameDecoder::encode_frame(&pkt, &mut frame).unwrap();

    // encode_frame rejects undersized destination.
    let mut small_dest = [0u8; 10];
    assert_eq!(
        FrameDecoder::encode_frame(&pkt, &mut small_dest),
        Err(FramingError::BufferTooSmall)
    );

    // feed_byte rejects frames exceeding packet_buf capacity and resets cleanly.
    let mut decoder = FrameDecoder::new();
    let mut small_pkt_buf = [0u8; 8];
    let mut saw_err = false;
    for &b in &frame[..frame_len] {
        if let Some(res) = decoder.feed_byte(b, &mut small_pkt_buf) {
            assert_eq!(res, Err(FramingError::FrameLengthExceeded));
            saw_err = true;
            break;
        }
    }
    assert!(saw_err);

    // Subsequent valid frame fits after reset.
    let mut large_pkt_buf = [0u8; 64];
    let mut decoded_len = None;
    for &b in &frame[..frame_len] {
        if let Some(res) = decoder.feed_byte(b, &mut large_pkt_buf) {
            decoded_len = Some(res.unwrap());
        }
    }
    assert_eq!(decoded_len, Some(pkt.total_length()));
}

#[test]
fn test_framing_decoder_reset_clears_partial_state() {
    let mut decoder = FrameDecoder::new();
    let mut buf = [0u8; 32];
    for &b in &CCSDS_ASM[..3] {
        assert!(decoder.feed_byte(b, &mut buf).is_none());
    }
    decoder.reset();
    // Sending only the final byte must not trigger sync after reset.
    assert!(decoder.feed_byte(CCSDS_ASM[3], &mut buf).is_none());
    assert!(decoder.feed_byte(0x00, &mut buf).is_none());
    assert!(decoder.feed_byte(0x08, &mut buf).is_none());
}

// ────────────────────────────────────────────────────────────────────────────
// 4. ECSS-E-ST-70-41C PUS-C ROUTER & SERVICE CONFORMANCE TESTS
// ────────────────────────────────────────────────────────────────────────────

#[test]
fn test_pus_header_encode_decode_and_truncation() {
    let hdr = PusHeader::new(services::TEST_SERVICE, subtypes::PING, 0x42, u64::MAX);
    let mut buf = [0u8; PUS_HEADER_SIZE];
    hdr.encode(&mut buf);
    let dec = PusHeader::decode(&buf).unwrap();
    assert_eq!(dec.version, 2);
    assert_eq!(dec.service_type, services::TEST_SERVICE);
    assert_eq!(dec.service_subtype, subtypes::PING);
    assert_eq!(dec.app_id, 0x42);
    assert_eq!(dec.timestamp_us, u64::MAX);

    for len in 0..PUS_HEADER_SIZE {
        assert!(PusHeader::decode(&buf[..len]).is_err());
    }
}

#[test]
fn test_pus_router_tc_17_1_ping_to_tm_17_2_pong() {
    let mut router = PusRouter::new(apid::OBC_HEALTH_TM);
    let mut hook = TestFlightHook::new(999_001);
    let mut tc_buf = [0u8; 64];
    let tc_len = build_tc(
        apid::OBC_HEALTH_TM,
        12,
        services::TEST_SERVICE,
        subtypes::PING,
        0x77,
        &[],
        &mut tc_buf,
    );

    let mut tm_buf = [0u8; 64];
    let tm_len = router
        .dispatch(&tc_buf[..tc_len], &mut hook, &mut tm_buf)
        .unwrap();
    let resp = SpacePacket::decode(&tm_buf[..tm_len]).unwrap();
    assert_eq!(resp.header.packet_type, PacketType::Telemetry);
    assert_eq!(resp.header.apid, apid::OBC_HEALTH_TM);
    assert_eq!(resp.header.seq_count, 0);
    let pus = resp.pus_header.unwrap();
    assert_eq!(pus.service_type, 17);
    assert_eq!(pus.service_subtype, 2);
    assert_eq!(pus.app_id, 0x77);
    assert_eq!(pus.timestamp_us, 999_001);
    assert!(resp.payload.is_empty());
}

#[test]
fn test_pus_router_tc_3_25_housekeeping_negative_temps_and_max_counters() {
    let mut router = PusRouter::new(apid::POWER_THERMAL_TM);
    let mut hook = TestFlightHook::new(777_777);
    let cases = [
        (-400i16, 0u32, 0u16),
        (-1i16, u32::MAX, u16::MAX),
        (i16::MIN, 0xDEAD_BEEFu32, 12345u16),
        (i16::MAX, 0xFFFF_FFFEu32, 65534u16),
    ];

    for (idx, &(temp, ticks, errs)) in cases.iter().enumerate() {
        hook.hk.temperature_celsius_x10 = temp;
        hook.hk.hw_ticks = ticks;
        hook.hk.error_counter = errs;
        hook.hk.accel_x_mg = i16::MIN;
        hook.hk.accel_y_mg = 0;
        hook.hk.accel_z_mg = i16::MAX;
        hook.hk.watchdog_feed_count = u16::MAX;

        let mut tc_buf = [0u8; 64];
        let tc_len = build_tc(
            apid::POWER_THERMAL_TM,
            idx as u16,
            services::HOUSEKEEPING,
            subtypes::HK_REPORT,
            0x02,
            &[],
            &mut tc_buf,
        );
        let mut tm_buf = [0u8; 128];
        let tm_len = router
            .dispatch(&tc_buf[..tc_len], &mut hook, &mut tm_buf)
            .unwrap();
        let resp = SpacePacket::decode(&tm_buf[..tm_len]).unwrap();
        let pus = resp.pus_header.unwrap();
        assert_eq!(pus.service_type, 3);
        assert_eq!(pus.service_subtype, 25);
        assert_eq!(resp.header.seq_count, idx as u16);

        let hk = HousekeepingReport::decode(resp.payload).unwrap();
        assert_eq!(hk.temperature_celsius_x10, temp);
        assert_eq!(hk.hw_ticks, ticks);
        assert_eq!(hk.error_counter, errs);
        assert_eq!(hk.accel_x_mg, i16::MIN);
        assert_eq!(hk.accel_z_mg, i16::MAX);
        assert_eq!(hk.watchdog_feed_count, u16::MAX);
    }
}

#[test]
fn test_pus_router_tc_8_1_all_valid_function_ids() {
    let mut router = PusRouter::new(apid::WATCHDOG_TC);
    let mut hook = TestFlightHook::new(10_000);
    let all_funcs = [
        (0x0001u16, FunctionId::SystemReboot),
        (0x0002, FunctionId::KickWatchdog),
        (0x0003, FunctionId::SampleImu),
        (0x0004, FunctionId::SampleTemperature),
        (0x0005, FunctionId::ResetErrorCounters),
        (0x0006, FunctionId::DeploySolarPanels),
        (0x0007, FunctionId::ForceSafeMode),
        (0x0008, FunctionId::ResumeNominal),
        (0x0009, FunctionId::StartSciencePayload),
    ];

    for (raw, expected) in all_funcs {
        let mut tc_buf = [0u8; 64];
        let tc_len = build_tc(
            apid::WATCHDOG_TC,
            raw,
            services::FUNCTION_MANAGEMENT,
            subtypes::PERFORM_FUNCTION,
            1,
            &raw.to_be_bytes(),
            &mut tc_buf,
        );
        let mut tm_buf = [0u8; 64];
        let tm_len = router
            .dispatch(&tc_buf[..tc_len], &mut hook, &mut tm_buf)
            .unwrap();
        assert_eq!(hook.last_func, Some(expected));

        let resp = SpacePacket::decode(&tm_buf[..tm_len]).unwrap();
        let pus = resp.pus_header.unwrap();
        assert_eq!(pus.service_type, services::TC_VERIFICATION);
        assert_eq!(pus.service_subtype, subtypes::TC_EXEC_SUCCESS);
        assert_eq!(resp.payload.len(), 4);
        assert_eq!(u16::from_be_bytes([resp.payload[2], resp.payload[3]]), raw);
    }
    assert_eq!(hook.exec_count, 9);
}

#[test]
fn test_pus_router_tc_8_1_invalid_function_ids_return_tm_1_8() {
    let mut router = PusRouter::new(apid::WATCHDOG_TC);
    let mut hook = TestFlightHook::new(20_000);

    for invalid_id in [0x0000u16, 0x000A, 0x00FF, 0xFFFF] {
        let mut tc_buf = [0u8; 64];
        let tc_len = build_tc(
            apid::WATCHDOG_TC,
            4,
            services::FUNCTION_MANAGEMENT,
            subtypes::PERFORM_FUNCTION,
            1,
            &invalid_id.to_be_bytes(),
            &mut tc_buf,
        );
        let mut tm_buf = [0u8; 64];
        let tm_len = router
            .dispatch(&tc_buf[..tc_len], &mut hook, &mut tm_buf)
            .unwrap();
        let resp = SpacePacket::decode(&tm_buf[..tm_len]).unwrap();
        let pus = resp.pus_header.unwrap();
        assert_eq!(pus.service_type, services::TC_VERIFICATION);
        assert_eq!(pus.service_subtype, subtypes::TC_EXEC_FAILURE);
        assert_eq!(resp.payload.len(), 6);
        assert_eq!(
            u16::from_be_bytes([resp.payload[4], resp.payload[5]]),
            PusFailureCode::UnsupportedService as u16
        );
    }
    assert_eq!(hook.exec_count, 0);
}

#[test]
fn test_pus_router_tc_8_1_short_payload_returns_invalid_param_length() {
    let mut router = PusRouter::new(apid::WATCHDOG_TC);
    let mut hook = TestFlightHook::new(30_000);

    for payload in [&[][..], &[0x02][..]] {
        let mut tc_buf = [0u8; 64];
        let tc_len = build_tc(
            apid::WATCHDOG_TC,
            9,
            services::FUNCTION_MANAGEMENT,
            subtypes::PERFORM_FUNCTION,
            1,
            payload,
            &mut tc_buf,
        );
        let mut tm_buf = [0u8; 64];
        let tm_len = router
            .dispatch(&tc_buf[..tc_len], &mut hook, &mut tm_buf)
            .unwrap();
        let resp = SpacePacket::decode(&tm_buf[..tm_len]).unwrap();
        let pus = resp.pus_header.unwrap();
        assert_eq!(pus.service_type, services::TC_VERIFICATION);
        assert_eq!(pus.service_subtype, subtypes::TC_EXEC_FAILURE);
        assert_eq!(
            u16::from_be_bytes([resp.payload[4], resp.payload[5]]),
            PusFailureCode::InvalidParamLength as u16
        );
    }
}

#[test]
fn test_pus_router_tc_8_1_hook_failure_returns_tm_1_8() {
    let mut router = PusRouter::new(apid::WATCHDOG_TC);
    let mut hook = TestFlightHook::new(40_000);
    hook.fail_with = Some(PusFailureCode::PermissionDenied);

    let mut tc_buf = [0u8; 64];
    let tc_len = build_tc(
        apid::WATCHDOG_TC,
        15,
        services::FUNCTION_MANAGEMENT,
        subtypes::PERFORM_FUNCTION,
        1,
        &0x0001u16.to_be_bytes(),
        &mut tc_buf,
    );
    let mut tm_buf = [0u8; 64];
    let tm_len = router
        .dispatch(&tc_buf[..tc_len], &mut hook, &mut tm_buf)
        .unwrap();
    let resp = SpacePacket::decode(&tm_buf[..tm_len]).unwrap();
    let pus = resp.pus_header.unwrap();
    assert_eq!(pus.service_type, 1);
    assert_eq!(pus.service_subtype, 8);
    assert_eq!(
        u16::from_be_bytes([resp.payload[4], resp.payload[5]]),
        PusFailureCode::PermissionDenied as u16
    );
}

#[test]
fn test_pus_router_unsupported_service_255_returns_tm_1_2() {
    let mut router = PusRouter::new(apid::OBC_HEALTH_TM);
    let mut hook = TestFlightHook::new(50_000);
    let mut tc_buf = [0u8; 64];
    let tc_len = build_tc(apid::OBC_HEALTH_TM, 21, 255, 1, 1, &[], &mut tc_buf);

    let mut tm_buf = [0u8; 64];
    let tm_len = router
        .dispatch(&tc_buf[..tc_len], &mut hook, &mut tm_buf)
        .unwrap();
    let resp = SpacePacket::decode(&tm_buf[..tm_len]).unwrap();
    let pus = resp.pus_header.unwrap();
    assert_eq!(pus.service_type, services::TC_VERIFICATION);
    assert_eq!(pus.service_subtype, subtypes::TC_ACCEPT_FAILURE);
    assert_eq!(
        u16::from_be_bytes([resp.payload[0], resp.payload[1]]),
        u16::from_be_bytes([tc_buf[0], tc_buf[1]])
    );
    assert_eq!(u16::from_be_bytes([resp.payload[2], resp.payload[3]]), 21);
    assert_eq!(
        u16::from_be_bytes([resp.payload[4], resp.payload[5]]),
        PusFailureCode::UnsupportedService as u16
    );
}

#[test]
fn test_pus_router_unsupported_subtype_returns_tm_1_2() {
    let mut router = PusRouter::new(apid::OBC_HEALTH_TM);
    let mut hook = TestFlightHook::new(60_000);

    for (svc, sub) in [(17u8, 99u8), (3, 1), (8, 2), (5, 1), (6, 1)] {
        let mut tc_buf = [0u8; 64];
        let tc_len = build_tc(apid::OBC_HEALTH_TM, 3, svc, sub, 1, &[], &mut tc_buf);
        let mut tm_buf = [0u8; 64];
        let tm_len = router
            .dispatch(&tc_buf[..tc_len], &mut hook, &mut tm_buf)
            .unwrap();
        let resp = SpacePacket::decode(&tm_buf[..tm_len]).unwrap();
        let pus = resp.pus_header.unwrap();
        assert_eq!(pus.service_type, 1);
        assert_eq!(pus.service_subtype, 2);
        assert_eq!(
            u16::from_be_bytes([resp.payload[4], resp.payload[5]]),
            PusFailureCode::UnsupportedService as u16
        );
    }
}

#[test]
fn test_pus_router_missing_secondary_header_returns_tm_1_2() {
    let mut router = PusRouter::new(apid::OBC_HEALTH_TM);
    let mut hook = TestFlightHook::new(70_000);
    let tc = SpacePacket::new_telecommand(apid::OBC_HEALTH_TM, 8, None, b"NOPUS").unwrap();
    let mut tc_buf = [0u8; 64];
    let tc_len = tc.serialize(&mut tc_buf).unwrap();

    let mut tm_buf = [0u8; 64];
    let tm_len = router
        .dispatch(&tc_buf[..tc_len], &mut hook, &mut tm_buf)
        .unwrap();
    let resp = SpacePacket::decode(&tm_buf[..tm_len]).unwrap();
    let pus = resp.pus_header.unwrap();
    assert_eq!(pus.service_type, 1);
    assert_eq!(pus.service_subtype, 2);
    assert_eq!(
        u16::from_be_bytes([resp.payload[4], resp.payload[5]]),
        PusFailureCode::UnsupportedService as u16
    );
}

#[test]
fn test_pus_router_rejects_telemetry_input() {
    let mut router = PusRouter::new(apid::OBC_HEALTH_TM);
    let mut hook = TestFlightHook::new(80_000);
    let pus = PusHeader::new(17, 1, 1, 80_000);
    let tm = SpacePacket::new_telemetry(apid::OBC_HEALTH_TM, 1, Some(pus), &[]).unwrap();
    let mut buf = [0u8; 64];
    let len = tm.serialize(&mut buf).unwrap();
    let mut out = [0u8; 64];
    assert_eq!(
        router.dispatch(&buf[..len], &mut hook, &mut out),
        Err(PacketError::InvalidPacket)
    );
}

#[test]
fn test_pus_router_rejects_corrupted_crc() {
    let mut router = PusRouter::new(apid::OBC_HEALTH_TM);
    let mut hook = TestFlightHook::new(81_000);
    let mut tc_buf = [0u8; 64];
    let tc_len = build_tc(apid::OBC_HEALTH_TM, 1, 17, 1, 1, &[], &mut tc_buf);
    tc_buf[tc_len - 1] ^= 0x01;
    let mut out = [0u8; 64];
    assert_eq!(
        router.dispatch(&tc_buf[..tc_len], &mut hook, &mut out),
        Err(PacketError::InvalidPacket)
    );
}

#[test]
fn test_pus_router_output_buffer_too_small() {
    let mut router = PusRouter::new(apid::OBC_HEALTH_TM);
    let mut hook = TestFlightHook::new(82_000);
    let mut tc_buf = [0u8; 64];
    let tc_len = build_tc(apid::OBC_HEALTH_TM, 1, 3, 25, 1, &[], &mut tc_buf);
    let mut tiny = [0u8; 16];
    assert_eq!(
        router.dispatch(&tc_buf[..tc_len], &mut hook, &mut tiny),
        Err(PacketError::BufferTooSmall)
    );
}

#[test]
fn test_pus1_verification_report_all_variants_and_errors() {
    let mut buf = [0u8; 6];

    let acc_ok = Pus1VerificationReport::AcceptanceSuccess {
        packet_id: 0x1810,
        packet_seq_ctrl: 0x0042,
    };
    assert_eq!(acc_ok.encode(&mut buf), Ok(4));
    assert_eq!(&buf[..4], &[0x18, 0x10, 0x00, 0x42]);
    assert_eq!(
        acc_ok.encode(&mut buf[..3]),
        Err(ServiceCodecError::BufferTooSmall)
    );

    let acc_fail = Pus1VerificationReport::AcceptanceFailure {
        packet_id: 0x1810,
        packet_seq_ctrl: 0x0043,
        failure_code: PusFailureCode::IllegalApid,
    };
    assert_eq!(acc_fail.encode(&mut buf), Ok(6));
    assert_eq!(
        &buf[4..6],
        &(PusFailureCode::IllegalApid as u16).to_be_bytes()
    );
    assert_eq!(
        acc_fail.encode(&mut buf[..5]),
        Err(ServiceCodecError::BufferTooSmall)
    );

    let exec_ok = Pus1VerificationReport::ExecutionSuccess {
        packet_id: 0x1840,
        packet_seq_ctrl: 0x3FFF,
    };
    assert_eq!(exec_ok.encode(&mut buf), Ok(4));

    let exec_fail = Pus1VerificationReport::ExecutionFailure {
        packet_id: 0x1840,
        packet_seq_ctrl: 0x0001,
        failure_code: PusFailureCode::InvalidCrc,
    };
    assert_eq!(exec_fail.encode(&mut buf), Ok(6));
    assert_eq!(
        &buf[4..6],
        &(PusFailureCode::InvalidCrc as u16).to_be_bytes()
    );
}

#[test]
fn test_event_report_all_severities_and_errors() {
    let severities = [
        EventSeverity::Informative,
        EventSeverity::Warning,
        EventSeverity::Critical,
    ];
    let mut buf = [0u8; EventReport::PAYLOAD_SIZE];
    for (idx, &sev) in severities.iter().enumerate() {
        let ev = EventReport {
            event_id: 0x5000 + idx as u16,
            severity: sev,
            aux_data: 0x0102_0304 + idx as u32,
        };
        assert_eq!(ev.encode(&mut buf), Ok(EventReport::PAYLOAD_SIZE));
        assert_eq!(EventReport::decode(&buf), Ok(ev));
    }

    assert_eq!(
        EventReport {
            event_id: 1,
            severity: EventSeverity::Warning,
            aux_data: 0,
        }
        .encode(&mut buf[..6]),
        Err(ServiceCodecError::BufferTooSmall)
    );
    assert_eq!(
        EventReport::decode(&buf[..6]),
        Err(ServiceCodecError::BufferTooSmall)
    );

    buf[2] = 3; // invalid severity discriminant
    assert_eq!(
        EventReport::decode(&buf),
        Err(ServiceCodecError::InvalidSeverity)
    );
}

#[test]
fn test_housekeeping_report_buffer_too_small() {
    let hook = TestFlightHook::new(0);
    let mut buf = [0u8; HousekeepingReport::PAYLOAD_SIZE - 1];
    assert_eq!(
        hook.hk.encode(&mut buf),
        Err(ServiceCodecError::BufferTooSmall)
    );
    assert_eq!(
        HousekeepingReport::decode(&buf),
        Err(ServiceCodecError::BufferTooSmall)
    );
}

#[test]
fn test_pus_router_deterministic_1000_packet_stress_loop() {
    let mut router = PusRouter::new(apid::OBC_HEALTH_TM);
    let mut hook = TestFlightHook::new(0);
    let mut tc_buf = [0u8; 64];
    let mut tm_buf = [0u8; 128];

    let mut ping_ok = 0u32;
    let mut hk_ok = 0u32;
    let mut fn_ok = 0u32;
    let mut nack_ok = 0u32;

    for i in 0u32..1_000 {
        hook.time_us = (i as u64) * 1_000;
        hook.hk.hw_ticks = i;
        hook.hk.temperature_celsius_x10 = (i as i16) - 500;
        hook.hk.error_counter = (i % 17) as u16;
        let seq = (i as u16) & MAX_SEQUENCE_COUNT;

        let tc_len = match i % 4 {
            0 => build_tc(apid::OBC_HEALTH_TM, seq, 17, 1, 1, &[], &mut tc_buf),
            1 => build_tc(apid::OBC_HEALTH_TM, seq, 3, 25, 1, &[], &mut tc_buf),
            2 => {
                let fid = ((i % 9) + 1) as u16;
                build_tc(
                    apid::WATCHDOG_TC,
                    seq,
                    8,
                    1,
                    1,
                    &fid.to_be_bytes(),
                    &mut tc_buf,
                )
            }
            _ => build_tc(apid::OBC_HEALTH_TM, seq, 255, 1, 1, &[], &mut tc_buf),
        };

        let tm_len = router
            .dispatch(&tc_buf[..tc_len], &mut hook, &mut tm_buf)
            .unwrap();
        let resp = SpacePacket::decode(&tm_buf[..tm_len]).unwrap();
        assert_eq!(resp.header.packet_type, PacketType::Telemetry);
        assert_eq!(resp.header.seq_count, seq);

        let pus = resp.pus_header.unwrap();
        assert_eq!(pus.timestamp_us, (i as u64) * 1_000);
        match i % 4 {
            0 => {
                assert_eq!((pus.service_type, pus.service_subtype), (17, 2));
                ping_ok += 1;
            }
            1 => {
                assert_eq!((pus.service_type, pus.service_subtype), (3, 25));
                let hk = HousekeepingReport::decode(resp.payload).unwrap();
                assert_eq!(hk.hw_ticks, i);
                assert_eq!(hk.temperature_celsius_x10, (i as i16) - 500);
                hk_ok += 1;
            }
            2 => {
                assert_eq!((pus.service_type, pus.service_subtype), (1, 7));
                fn_ok += 1;
            }
            _ => {
                assert_eq!((pus.service_type, pus.service_subtype), (1, 2));
                assert_eq!(
                    u16::from_be_bytes([resp.payload[4], resp.payload[5]]),
                    PusFailureCode::UnsupportedService as u16
                );
                nack_ok += 1;
            }
        }
    }

    assert_eq!(ping_ok, 250);
    assert_eq!(hk_ok, 250);
    assert_eq!(fn_ok, 250);
    assert_eq!(nack_ok, 250);
    assert_eq!(hook.exec_count, 250);
}

// ────────────────────────────────────────────────────────────────────────────
// 5. NASA cFS & ISL CONFORMANCE TESTS
// ────────────────────────────────────────────────────────────────────────────

#[test]
fn test_cfs_msg_id_build_and_extract() {
    let mid_cmd = CfsSoftwareBusMessage::build_msg_id(0x0080, true, true);
    assert_eq!(mid_cmd, cfs_msg_id::PAYLOAD_APP_CMD_MID);
    assert!(CfsSoftwareBusMessage::is_command(mid_cmd));
    assert_eq!(CfsSoftwareBusMessage::extract_apid(mid_cmd), 0x0080);

    let mid_tlm = CfsSoftwareBusMessage::build_msg_id(0x0080, false, true);
    assert_eq!(mid_tlm, cfs_msg_id::PAYLOAD_APP_TLM_MID);
    assert!(!CfsSoftwareBusMessage::is_command(mid_tlm));
    assert_eq!(CfsSoftwareBusMessage::extract_apid(mid_tlm), 0x0080);
}

#[test]
fn test_cfs_command_header_errors() {
    let hdr = CfsCommandHeader {
        command_code: 7,
        checksum: 0xAA,
    };
    let mut buf = [0u8; 2];
    assert_eq!(hdr.encode(&mut buf[..1]), Err(PacketError::BufferTooSmall));
    assert_eq!(
        CfsCommandHeader::decode(&buf[..1]),
        Err(PacketError::InvalidSecondaryHeader)
    );
    assert_eq!(hdr.encode(&mut buf), Ok(2));
    assert_eq!(CfsCommandHeader::decode(&buf), Ok(hdr));
}

#[test]
fn test_cfs_telemetry_roundtrip_and_crc_failure() {
    let msg = CfsSoftwareBusMessage {
        msg_id: cfs_msg_id::CFE_ES_HK_TLM_MID,
        sequence_count: 100,
        cmd_header: None,
        payload: b"CFE_HK",
    };
    let mut buf = [0u8; 64];
    let n = msg.encode_to_space_packet(&mut buf).unwrap();
    let dec = CfsSoftwareBusMessage::decode_from_space_packet(&buf[..n]).unwrap();
    assert_eq!(
        dec.msg_id,
        CfsSoftwareBusMessage::build_msg_id(0, false, false)
    );
    assert_eq!(dec.sequence_count, 100);
    assert!(dec.cmd_header.is_none());
    assert_eq!(dec.payload, b"CFE_HK");

    buf[n - 1] ^= 0xFF;
    assert_eq!(
        CfsSoftwareBusMessage::decode_from_space_packet(&buf[..n]),
        Err(PacketError::CrcMismatch)
    );
}

#[test]
fn test_cfs_encode_oversized_and_decode_incomplete() {
    let big_payload = std::vec![0u8; 65535];
    let msg = CfsSoftwareBusMessage {
        msg_id: cfs_msg_id::PAYLOAD_APP_TLM_MID,
        sequence_count: 0,
        cmd_header: None,
        payload: &big_payload,
    };
    let mut buf = [0u8; 64];
    assert_eq!(
        msg.encode_to_space_packet(&mut buf),
        Err(PacketError::LengthExceeded)
    );

    let short_msg = CfsSoftwareBusMessage {
        msg_id: cfs_msg_id::PAYLOAD_APP_TLM_MID,
        sequence_count: 1,
        cmd_header: None,
        payload: b"ABCD",
    };
    let n = short_msg.encode_to_space_packet(&mut buf).unwrap();
    assert_eq!(
        CfsSoftwareBusMessage::decode_from_space_packet(&buf[..n - 1]),
        Err(PacketError::IncompletePacket)
    );
    assert_eq!(
        CfsSoftwareBusMessage::decode_from_space_packet(&buf[..5]),
        Err(PacketError::InvalidPacket)
    );
}

#[test]
fn test_isl_header_ttl_clamping_and_buffer_errors() {
    let low = IslHeader::new(1, 2, 0, IslPriority::BulkScience);
    assert_eq!(low.ttl, 1);

    let high = IslHeader::new(1, 2, 250, IslPriority::TelecommandRelay);
    assert_eq!(high.ttl, MAX_TTL);

    let mut buf = [0u8; ISL_HEADER_SIZE - 1];
    assert_eq!(low.encode(&mut buf), Err(IslError::BufferTooSmall));
    assert_eq!(IslHeader::decode(&buf), Err(IslError::BufferTooSmall));
}

#[test]
fn test_isl_route_table_capacity_update_remove_and_default_gateway() {
    let mut table = IslRouteTable::default();
    for i in 0..MAX_ROUTES {
        assert_eq!(table.add_route(100 + i as u16, 200 + i as u16, 10), Ok(()));
    }
    assert_eq!(table.add_route(999, 300, 1), Err(IslError::RouteTableFull));

    // Updating an existing route succeeds even when table is full.
    assert_eq!(table.add_route(100, 500, 2), Ok(()));
    assert_eq!(table.lookup(100), Some(500));

    // Removing a route frees a slot and falls back to default gateway.
    table.default_gateway = Some(777);
    table.remove_route(100);
    assert_eq!(table.lookup(100), Some(777));
    assert_eq!(table.add_route(999, 300, 1), Ok(()));
    assert_eq!(table.lookup(999), Some(300));
}

#[test]
fn test_isl_router_ground_downlink_broadcast_and_no_route() {
    let mut router = IslRouter::new(10);
    router.set_ground_contact(true);

    let mut to_ground = IslHeader::new(20, SCID_GROUND_GATEWAY, 5, IslPriority::Housekeeping);
    assert_eq!(
        router.route_packet(&mut to_ground, 1),
        Ok(IslRoutingDecision::DownlinkToGround)
    );
    assert_eq!(router.downlinked_count, 1);

    let mut broadcast = IslHeader::new(20, SCID_BROADCAST, 5, IslPriority::CriticalAlert);
    assert_eq!(
        router.route_packet(&mut broadcast, 2),
        Ok(IslRoutingDecision::DeliverLocal)
    );
    assert_eq!(router.delivered_count, 1);

    let mut unreachable = IslHeader::new(20, 999, 5, IslPriority::BulkScience);
    assert_eq!(
        router.route_packet(&mut unreachable, 3),
        Err(IslDropReason::NoRoute)
    );
}
