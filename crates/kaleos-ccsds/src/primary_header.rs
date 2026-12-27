// SPDX-License-Identifier: Apache-2.0 OR MIT

//! # CCSDS 133.0-B-1 Space Packet Primary Header
//!
//! Provides encoding, decoding, and validation for the 6-byte CCSDS Space Packet
//! Primary Header standard used across NASA, ESA, and international space agencies.

/// Size of the CCSDS Primary Header in bytes.
pub const CCSDS_PRIMARY_HEADER_SIZE: usize = 6;

/// Maximum valid APID (11-bit field: 0..=2047).
pub const MAX_APID: u16 = 0x07FF;

/// Standard CCSDS Idle Packet APID.
pub const APID_IDLE: u16 = 0x07FF;

/// Maximum Packet Sequence Count (14-bit field: 0..=16383).
pub const MAX_SEQUENCE_COUNT: u16 = 0x3FFF;

/// Space Packet Type (Telemetry vs Telecommand).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketType {
    /// Telemetry (TM) from satellite/payload to ground.
    Telemetry = 0,
    /// Telecommand (TC) from ground to satellite.
    Telecommand = 1,
}

/// Packet Segmentation Flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceFlags {
    /// Continuation segment of fragmented packet.
    ContinuationSegment = 0b00,
    /// First segment of fragmented packet.
    FirstSegment = 0b01,
    /// Last segment of fragmented packet.
    LastSegment = 0b10,
    /// Standalone unsegmented packet (most common).
    Unsegmented = 0b11,
}

impl SequenceFlags {
    /// Converts raw 2-bit value to `SequenceFlags`.
    #[inline(always)]
    pub const fn from_raw(raw: u8) -> Self {
        match raw & 0b11 {
            0b00 => Self::ContinuationSegment,
            0b01 => Self::FirstSegment,
            0b10 => Self::LastSegment,
            _ => Self::Unsegmented,
        }
    }
}

/// CCSDS Space Packet Primary Header (6 octets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrimaryHeader {
    /// Packet Version Number (3 bits; must be 0 for CCSDS Space Packets).
    pub version: u8,
    /// Packet Type (1 bit: TM = 0, TC = 1).
    pub packet_type: PacketType,
    /// Secondary Header Flag (1 bit: 1 = has secondary header, 0 = no).
    pub has_secondary_header: bool,
    /// Application Process Identifier (11 bits: 0..=2047).
    pub apid: u16,
    /// Sequence Flags (2 bits).
    pub seq_flags: SequenceFlags,
    /// Packet Sequence Count (14 bits: 0..=16383).
    pub seq_count: u16,
    /// Packet Data Length (16 bits: length of Packet Data Field minus 1).
    pub data_length: u16,
}

impl PrimaryHeader {
    /// Creates a new Telemetry (TM) primary header.
    #[inline(always)]
    pub const fn new_telemetry(
        apid: u16,
        seq_count: u16,
        data_field_len: u16,
        has_sec_header: bool,
    ) -> Self {
        Self {
            version: 0,
            packet_type: PacketType::Telemetry,
            has_secondary_header: has_sec_header,
            apid: apid & MAX_APID,
            seq_flags: SequenceFlags::Unsegmented,
            seq_count: seq_count & MAX_SEQUENCE_COUNT,
            data_length: data_field_len.saturating_sub(1),
        }
    }

    /// Creates a new Telecommand (TC) primary header.
    #[inline(always)]
    pub const fn new_telecommand(
        apid: u16,
        seq_count: u16,
        data_field_len: u16,
        has_sec_header: bool,
    ) -> Self {
        Self {
            version: 0,
            packet_type: PacketType::Telecommand,
            has_secondary_header: has_sec_header,
            apid: apid & MAX_APID,
            seq_flags: SequenceFlags::Unsegmented,
            seq_count: seq_count & MAX_SEQUENCE_COUNT,
            data_length: data_field_len.saturating_sub(1),
        }
    }

    /// Encodes the primary header into a 6-byte buffer.
    pub fn encode(&self, dest: &mut [u8; CCSDS_PRIMARY_HEADER_SIZE]) {
        // Octet 0 & 1: Packet ID
        let mut packet_id: u16 = ((self.version as u16) & 0x07) << 13;
        if self.packet_type == PacketType::Telecommand {
            packet_id |= 1 << 12;
        }
        if self.has_secondary_header {
            packet_id |= 1 << 11;
        }
        packet_id |= self.apid & MAX_APID;
        dest[0..2].copy_from_slice(&packet_id.to_be_bytes());

        // Octet 2 & 3: Packet Sequence Control
        let seq_ctrl: u16 = ((self.seq_flags as u16) << 14) | (self.seq_count & MAX_SEQUENCE_COUNT);
        dest[2..4].copy_from_slice(&seq_ctrl.to_be_bytes());

        // Octet 4 & 5: Packet Data Length
        dest[4..6].copy_from_slice(&self.data_length.to_be_bytes());
    }

    /// Decodes a primary header from a byte slice.
    pub fn decode(src: &[u8]) -> Result<Self, &'static str> {
        if src.len() < CCSDS_PRIMARY_HEADER_SIZE {
            return Err("Buffer too short for CCSDS Primary Header");
        }

        let packet_id = u16::from_be_bytes([src[0], src[1]]);
        let seq_ctrl = u16::from_be_bytes([src[2], src[3]]);
        let data_len = u16::from_be_bytes([src[4], src[5]]);

        let version = ((packet_id >> 13) & 0x07) as u8;
        if version != 0 {
            return Err("Invalid CCSDS Version Number (must be 0)");
        }

        let p_type = if (packet_id & (1 << 12)) != 0 {
            PacketType::Telecommand
        } else {
            PacketType::Telemetry
        };

        let has_sec = (packet_id & (1 << 11)) != 0;
        let apid = packet_id & MAX_APID;

        let seq_flags = SequenceFlags::from_raw(((seq_ctrl >> 14) & 0x03) as u8);
        let seq_count = seq_ctrl & MAX_SEQUENCE_COUNT;

        Ok(Self {
            version,
            packet_type: p_type,
            has_secondary_header: has_sec,
            apid,
            seq_flags,
            seq_count,
            data_length: data_len,
        })
    }

    /// Returns the total size of the space packet in bytes (Header + Data Field).
    #[inline(always)]
    pub const fn total_packet_size(&self) -> usize {
        CCSDS_PRIMARY_HEADER_SIZE + (self.data_length as usize) + 1
    }
}
