// SPDX-License-Identifier: Apache-2.0 OR MIT

//! # Zero-Alloc Space Packet Serializer & Deserializer
//!
//! Implements complete packet construction, CRC-16 calculation, and
//! zero-copy parsing for CCSDS / ECSS-E-ST-70-41C space communications.

use crate::crc16::{crc16_ccsd, verify_crc};
use crate::primary_header::{PrimaryHeader, CCSDS_PRIMARY_HEADER_SIZE};
use crate::pus::{PusHeader, PUS_HEADER_SIZE};

/// Error conditions encountered during space packet parsing or serialization.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum PacketError {
    /// Provided destination buffer is too small.
    BufferTooSmall,
    /// Declared data field length exceeds 65536 bytes limit.
    LengthExceeded,
    /// Packet is malformed or shorter than primary header + CRC.
    InvalidPacket,
    /// Declared length in primary header is greater than buffer slice.
    IncompletePacket,
    /// CRC-16 checksum integrity verification failed.
    CrcMismatch,
    /// Secondary header data field is invalid or shorter than required.
    InvalidSecondaryHeader,
}

impl From<&'static str> for PacketError {
    fn from(s: &'static str) -> Self {
        if s.contains("CRC") {
            PacketError::CrcMismatch
        } else if s.contains("small") {
            PacketError::BufferTooSmall
        } else if s.contains("exceed") {
            PacketError::LengthExceeded
        } else {
            PacketError::InvalidPacket
        }
    }
}

/// A complete, validated CCSDS Space Packet holding borrowed payload slices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpacePacket<'a> {
    /// 6-byte CCSDS Primary Header.
    pub header: PrimaryHeader,
    /// Optional ECSS PUS Secondary Header.
    pub pus_header: Option<PusHeader>,
    /// User payload data slice (zero-copy borrow).
    pub payload: &'a [u8],
}

impl<'a> SpacePacket<'a> {
    /// Constructs a direct SpacePacket with given primary header, optional PUS header, and payload.
    pub const fn new(
        header: PrimaryHeader,
        pus_header: Option<PusHeader>,
        payload: &'a [u8],
    ) -> Self {
        Self {
            header,
            pus_header,
            payload,
        }
    }

    /// Returns the total wire length of the space packet including primary header, secondary header, payload, and CRC-16.
    pub fn total_length(&self) -> usize {
        self.header.total_packet_size()
    }

    /// Serializes space packet into destination slice (alias to `serialize`).
    pub fn encode(&self, dest: &mut [u8]) -> Result<usize, &'static str> {
        self.serialize(dest)
    }

    /// Deserializes space packet from source slice (alias to `parse`).
    pub fn decode(src: &'a [u8]) -> Result<Self, &'static str> {
        Self::parse(src)
    }

    /// Constructs a Telemetry (TM) space packet.
    pub fn new_telemetry(
        apid: u16,
        seq_count: u16,
        pus: Option<PusHeader>,
        payload: &'a [u8],
    ) -> Result<Self, &'static str> {
        let sec_len = if pus.is_some() { PUS_HEADER_SIZE } else { 0 };
        // Total data field = secondary header + payload + 2 bytes CRC
        let data_field_len = sec_len + payload.len() + 2;
        if data_field_len > 65536 {
            return Err("Packet data field exceeds 65536 bytes limit");
        }

        let mut header = PrimaryHeader::new_telemetry(apid, seq_count, 1, pus.is_some());
        header.data_length = (data_field_len - 1) as u16;

        Ok(Self {
            header,
            pus_header: pus,
            payload,
        })
    }

    /// Constructs a Telecommand (TC) space packet.
    pub fn new_telecommand(
        apid: u16,
        seq_count: u16,
        pus: Option<PusHeader>,
        payload: &'a [u8],
    ) -> Result<Self, &'static str> {
        let sec_len = if pus.is_some() { PUS_HEADER_SIZE } else { 0 };
        let data_field_len = sec_len + payload.len() + 2;
        if data_field_len > 65536 {
            return Err("Packet data field exceeds 65536 bytes limit");
        }

        let mut header = PrimaryHeader::new_telecommand(apid, seq_count, 1, pus.is_some());
        header.data_length = (data_field_len - 1) as u16;

        Ok(Self {
            header,
            pus_header: pus,
            payload,
        })
    }

    /// Serializes the space packet into a destination buffer with CRC-16 appended.
    ///
    /// Returns the exact number of bytes written.
    pub fn serialize(&self, dest: &mut [u8]) -> Result<usize, &'static str> {
        let total_size = self.header.total_packet_size();
        if dest.len() < total_size {
            return Err("Destination buffer too small for Space Packet");
        }

        let mut offset = 0;

        // 1. Encode Primary Header (6 bytes)
        let mut hdr_bytes = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
        self.header.encode(&mut hdr_bytes);
        dest[offset..offset + CCSDS_PRIMARY_HEADER_SIZE].copy_from_slice(&hdr_bytes);
        offset += CCSDS_PRIMARY_HEADER_SIZE;

        // 2. Encode PUS Secondary Header if present (12 bytes)
        if let Some(pus) = &self.pus_header {
            let mut pus_bytes = [0u8; PUS_HEADER_SIZE];
            pus.encode(&mut pus_bytes);
            dest[offset..offset + PUS_HEADER_SIZE].copy_from_slice(&pus_bytes);
            offset += PUS_HEADER_SIZE;
        }

        // 3. Copy Payload
        dest[offset..offset + self.payload.len()].copy_from_slice(self.payload);
        offset += self.payload.len();

        // 4. Calculate and append CRC-16 over all header + data bytes
        let crc = crc16_ccsd(&dest[..offset]);
        dest[offset..offset + 2].copy_from_slice(&crc.to_be_bytes());
        offset += 2;

        Ok(offset)
    }

    /// Parses and validates a space packet from raw incoming bytes.
    ///
    /// Verifies packet boundaries and validates CRC-16 checksum integrity.
    pub fn parse(src: &'a [u8]) -> Result<Self, &'static str> {
        if src.len() < CCSDS_PRIMARY_HEADER_SIZE + 2 {
            return Err("Buffer too short to contain a valid CCSDS packet with CRC");
        }

        // Decode Primary Header
        let header = PrimaryHeader::decode(src)?;
        let total_size = header.total_packet_size();
        if src.len() < total_size {
            return Err("Packet buffer shorter than length declared in primary header");
        }

        let packet_slice = &src[..total_size];

        // Validate CRC-16 integrity over the entire packet frame
        if !verify_crc(packet_slice) {
            return Err("CRC-16 integrity verification failed (corrupted space packet)");
        }

        let mut offset = CCSDS_PRIMARY_HEADER_SIZE;
        let data_field_len = (header.data_length as usize) + 1;
        // Last 2 bytes of data field are the CRC-16 checksum
        let payload_and_sec_len = data_field_len.saturating_sub(2);

        // Decode PUS Secondary Header if flagged
        let pus_header = if header.has_secondary_header {
            if payload_and_sec_len < PUS_HEADER_SIZE {
                return Err("Data field too short for declared PUS secondary header");
            }
            let pus = PusHeader::decode(&packet_slice[offset..offset + PUS_HEADER_SIZE])?;
            offset += PUS_HEADER_SIZE;
            Some(pus)
        } else {
            None
        };

        // Slice payload
        let payload_len = total_size - offset - 2;
        let payload = &packet_slice[offset..offset + payload_len];

        Ok(Self {
            header,
            pus_header,
            payload,
        })
    }
}
