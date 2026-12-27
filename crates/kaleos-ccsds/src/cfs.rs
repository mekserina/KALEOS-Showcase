// SPDX-License-Identifier: Apache-2.0 OR MIT

//! # NASA Core Flight System (cFS) / Core Flight Executive (cFE) Software Bus Bridge
//!
//! Provides ABI and wire compatibility with NASA cFS Software Bus messages (`CFE_SB_Msg_t`).
//!
//! Allows aerospace flight software written for NASA cFS to communicate directly
//! with KALEOS microkernel services and drivers without protocol conversion.

use crate::packet::PacketError;
use crate::primary_header::{PacketType, PrimaryHeader, CCSDS_PRIMARY_HEADER_SIZE};

/// Standard NASA cFS Core Flight Executive Message IDs (MID).
pub mod msg_id {
    /// CFE Executive Services Commands (Reset, Task Management).
    pub const CFE_ES_CMD_MID: u16 = 0x1806;
    /// CFE Executive Services Housekeeping Telemetry.
    pub const CFE_ES_HK_TLM_MID: u16 = 0x0800;
    /// CFE Event Services Commands (Filter, Log Mode).
    pub const CFE_EVS_CMD_MID: u16 = 0x1801;
    /// CFE Software Bus Commands (Route, Subscription).
    pub const CFE_SB_CMD_MID: u16 = 0x1803;
    /// CFE Time Services Commands (Clock Sync, Tone).
    pub const CFE_TIME_CMD_MID: u16 = 0x1805;
    /// Generic Payload / Sensor Application Command.
    pub const PAYLOAD_APP_CMD_MID: u16 = 0x1880;
    /// Generic Payload / Sensor Application Telemetry.
    pub const PAYLOAD_APP_TLM_MID: u16 = 0x0880;
}

/// Bitmask definitions for NASA cFS Message ID (MID) encoding.
const CFE_SB_CMD_DIR_BIT: u16 = 0x1000;
const CFE_SB_SEC_HDR_BIT: u16 = 0x0800;
const CFE_SB_APID_MASK: u16 = 0x07FF;

/// NASA cFS Command Secondary Header (`CFE_SB_CmdHdr_t`).
///
/// Contains command code (function code) and an 8-bit checksum.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct CfsCommandHeader {
    /// Command execution code / function ID (`CmdCode`).
    pub command_code: u8,
    /// 8-bit command checksum.
    pub checksum: u8,
}

impl CfsCommandHeader {
    /// Byte length of cFS command secondary header.
    pub const SIZE: usize = 2;

    /// Serializes command header to slice.
    pub fn encode(&self, dest: &mut [u8]) -> Result<usize, PacketError> {
        if dest.len() < Self::SIZE {
            return Err(PacketError::BufferTooSmall);
        }
        dest[0] = self.command_code;
        dest[1] = self.checksum;
        Ok(Self::SIZE)
    }

    /// Deserializes command header from slice.
    pub fn decode(src: &[u8]) -> Result<Self, PacketError> {
        if src.len() < Self::SIZE {
            return Err(PacketError::InvalidSecondaryHeader);
        }
        Ok(Self {
            command_code: src[0],
            checksum: src[1],
        })
    }
}

/// NASA cFS Software Bus Message wrapper.
#[derive(Debug, PartialEq, Eq)]
pub struct CfsSoftwareBusMessage<'a> {
    /// NASA cFS 16-bit Message ID (`CFE_SB_MsgId_t`).
    pub msg_id: u16,
    /// Packet sequence count.
    pub sequence_count: u16,
    /// Optional command header (present on command packets).
    pub cmd_header: Option<CfsCommandHeader>,
    /// Application payload data.
    pub payload: &'a [u8],
}

impl<'a> CfsSoftwareBusMessage<'a> {
    /// Constructs a cFS Message ID from APID, type, and secondary header presence.
    pub const fn build_msg_id(apid: u16, is_command: bool, has_sec_hdr: bool) -> u16 {
        let mut mid = apid & CFE_SB_APID_MASK;
        if is_command {
            mid |= CFE_SB_CMD_DIR_BIT;
        }
        if has_sec_hdr {
            mid |= CFE_SB_SEC_HDR_BIT;
        }
        mid
    }

    /// Resolves APID from a NASA cFS Message ID.
    pub const fn extract_apid(msg_id: u16) -> u16 {
        msg_id & CFE_SB_APID_MASK
    }

    /// Checks if the message ID designates a Telecommand.
    pub const fn is_command(msg_id: u16) -> bool {
        (msg_id & CFE_SB_CMD_DIR_BIT) != 0
    }

    /// Encodes a cFS Software Bus message into a standard CCSDS Space Packet wire buffer.
    pub fn encode_to_space_packet(&self, dest: &mut [u8]) -> Result<usize, PacketError> {
        let is_cmd = Self::is_command(self.msg_id);
        let apid = Self::extract_apid(self.msg_id);

        let sec_hdr_len = if self.cmd_header.is_some() {
            CfsCommandHeader::SIZE
        } else {
            0
        };
        let total_data_len = sec_hdr_len + self.payload.len() + 2; // +2 for CRC
        if total_data_len > 65536 {
            return Err(PacketError::LengthExceeded);
        }

        let mut prim_header = if is_cmd {
            PrimaryHeader::new_telecommand(apid, self.sequence_count, 1, self.cmd_header.is_some())
        } else {
            PrimaryHeader::new_telemetry(apid, self.sequence_count, 1, false)
        };
        prim_header.data_length = (total_data_len - 1) as u16;

        if dest.len() < CCSDS_PRIMARY_HEADER_SIZE + total_data_len {
            return Err(PacketError::BufferTooSmall);
        }

        // 1. Write primary header
        let mut prim_buf = [0u8; CCSDS_PRIMARY_HEADER_SIZE];
        prim_header.encode(&mut prim_buf);
        dest[..CCSDS_PRIMARY_HEADER_SIZE].copy_from_slice(&prim_buf);
        let mut offset = CCSDS_PRIMARY_HEADER_SIZE;

        // 2. Write command header if present
        if let Some(cmd) = self.cmd_header {
            cmd.encode(&mut dest[offset..offset + CfsCommandHeader::SIZE])?;
            offset += CfsCommandHeader::SIZE;
        }

        // 3. Write payload
        dest[offset..offset + self.payload.len()].copy_from_slice(self.payload);
        offset += self.payload.len();

        // 4. Calculate and append CRC-16
        let crc = crate::crc16::crc16_ccsd(&dest[..offset]);
        dest[offset..offset + 2].copy_from_slice(&crc.to_be_bytes());
        offset += 2;

        Ok(offset)
    }

    /// Parses a raw wire buffer into a cFS Software Bus Message.
    pub fn decode_from_space_packet(src: &'a [u8]) -> Result<Self, PacketError> {
        if src.len() < CCSDS_PRIMARY_HEADER_SIZE + 2 {
            return Err(PacketError::InvalidPacket);
        }

        let header = PrimaryHeader::decode(src).map_err(|_| PacketError::InvalidPacket)?;
        let total_size = header.total_packet_size();
        if src.len() < total_size {
            return Err(PacketError::IncompletePacket);
        }

        let packet_slice = &src[..total_size];
        if !crate::crc16::verify_crc(packet_slice) {
            return Err(PacketError::CrcMismatch);
        }

        let is_cmd = header.packet_type == PacketType::Telecommand;
        let msg_id = Self::build_msg_id(header.apid, is_cmd, header.has_secondary_header);

        let data_field = &packet_slice[CCSDS_PRIMARY_HEADER_SIZE..total_size - 2];

        let (cmd_hdr, payload) =
            if is_cmd && header.has_secondary_header && data_field.len() >= CfsCommandHeader::SIZE {
                let cmd = CfsCommandHeader::decode(&data_field[..CfsCommandHeader::SIZE])?;
                (Some(cmd), &data_field[CfsCommandHeader::SIZE..])
            } else {
                (None, data_field)
            };

        Ok(Self {
            msg_id,
            sequence_count: header.seq_count,
            cmd_header: cmd_hdr,
            payload,
        })
    }
}
