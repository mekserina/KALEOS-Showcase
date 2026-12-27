// SPDX-License-Identifier: Apache-2.0 OR MIT

//! # CCSDS TM/TC Stream Synchronization and Framing
//!
//! Implements frame synchronization adhering to CCSDS 131.0-B-4 (TM Synchronization and Channel Coding)
//! using standard Attached Synchronization Markers (ASM) and bounded, zero-alloc state machines.

use crate::packet::SpacePacket;

/// Canonical 32-bit Attached Synchronization Marker (ASM) defined by CCSDS 131.0-B-4.
/// Value: `0x1ACFFC1D` (in big-endian byte sequence: `[0x1A, 0xCF, 0xFC, 0x1D]`).
pub const CCSDS_ASM: [u8; 4] = [0x1A, 0xCF, 0xFC, 0x1D];

/// Framing error definitions for stream decoding.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum FramingError {
    /// Provided buffer is too small to contain frame header and packet.
    BufferTooSmall,
    /// Frame length exceeds the maximum allowable MTU limit.
    FrameLengthExceeded,
    /// ASM sync marker not found or corrupted.
    SyncMarkerMissing,
    /// Underlying CCSDS space packet decoding error.
    PacketError,
}

/// Bounded stream decoder for extracting CCSDS packets from raw serial (UART) or network (UDP) streams.
///
/// Designed to handle chunked bytes without heap allocation.
pub struct FrameDecoder {
    sync_window: [u8; 4],
    sync_matched: bool,
    expected_len: usize,
    collected_len: usize,
}

impl Default for FrameDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameDecoder {
    /// Creates a fresh frame decoder in search mode.
    pub const fn new() -> Self {
        Self {
            sync_window: [0u8; 4],
            sync_matched: false,
            expected_len: 0,
            collected_len: 0,
        }
    }

    /// Resets decoder state back to search mode.
    pub fn reset(&mut self) {
        self.sync_window = [0u8; 4];
        self.sync_matched = false;
        self.expected_len = 0;
        self.collected_len = 0;
    }

    /// Feeds an incoming byte from serial/stream into the sliding sync window.
    ///
    /// Returns `Some(Ok(packet_len))` when a complete packet is received into `packet_buf`.
    pub fn feed_byte(
        &mut self,
        byte: u8,
        packet_buf: &mut [u8],
    ) -> Option<Result<usize, FramingError>> {
        if !self.sync_matched {
            self.sync_window[0] = self.sync_window[1];
            self.sync_window[1] = self.sync_window[2];
            self.sync_window[2] = self.sync_window[3];
            self.sync_window[3] = byte;

            if self.sync_window == CCSDS_ASM {
                self.sync_matched = true;
                self.expected_len = 0;
                self.collected_len = 0;
            }
            return None;
        }

        // Reading 2-byte length
        if self.expected_len == 0 {
            if self.collected_len == 0 {
                self.sync_window[0] = byte;
                self.collected_len = 1;
                return None;
            } else {
                let len = u16::from_be_bytes([self.sync_window[0], byte]) as usize;
                if len > packet_buf.len() {
                    self.reset();
                    return Some(Err(FramingError::FrameLengthExceeded));
                }
                self.expected_len = len;
                self.collected_len = 0;
                return None;
            }
        }

        // Collecting packet bytes
        if self.collected_len < self.expected_len {
            packet_buf[self.collected_len] = byte;
            self.collected_len += 1;

            if self.collected_len == self.expected_len {
                let final_len = self.expected_len;
                self.reset();
                return Some(Ok(final_len));
            }
        }

        None
    }

    /// Encloses a CCSDS `SpacePacket` into an ASM-prefixed frame.
    ///
    /// Frame format:
    /// - `[0..4]`: ASM (`0x1ACFFC1D`)
    /// - `[4..6]`: Total packet length (Big-Endian u16)
    /// - `[6..]`: Raw CCSDS SpacePacket bytes (Primary Header + PUS + Payload + CRC-16)
    ///
    /// Returns the total bytes written into `dest`.
    pub fn encode_frame(packet: &SpacePacket, dest: &mut [u8]) -> Result<usize, FramingError> {
        let packet_len = packet.total_length();
        let total_frame_len = 4 + 2 + packet_len;

        if dest.len() < total_frame_len {
            return Err(FramingError::BufferTooSmall);
        }

        // 1. Write ASM
        dest[0..4].copy_from_slice(&CCSDS_ASM);

        // 2. Write 16-bit packet length
        let len_bytes = (packet_len as u16).to_be_bytes();
        dest[4] = len_bytes[0];
        dest[5] = len_bytes[1];

        // 3. Write CCSDS Space Packet
        let written = packet
            .encode(&mut dest[6..6 + packet_len])
            .map_err(|_| FramingError::PacketError)?;

        Ok(4 + 2 + written)
    }

    /// Scans a contiguous memory slice for an ASM-delimited frame and decodes the embedded SpacePacket.
    ///
    /// Returns `(packet, total_frame_bytes_consumed)`.
    pub fn decode_frame<'a>(src: &'a [u8]) -> Result<(SpacePacket<'a>, usize), FramingError> {
        if src.len() < 6 + crate::primary_header::CCSDS_PRIMARY_HEADER_SIZE + 2 {
            return Err(FramingError::BufferTooSmall);
        }

        // Look for ASM
        let mut asm_offset = None;
        for i in 0..=src.len().saturating_sub(6) {
            if src[i..i + 4] == CCSDS_ASM {
                asm_offset = Some(i);
                break;
            }
        }

        let offset = asm_offset.ok_or(FramingError::SyncMarkerMissing)?;
        let frame_payload = &src[offset + 4..];

        if frame_payload.len() < 2 {
            return Err(FramingError::BufferTooSmall);
        }

        let packet_len = u16::from_be_bytes([frame_payload[0], frame_payload[1]]) as usize;
        let packet_bytes = &frame_payload[2..];

        if packet_bytes.len() < packet_len {
            return Err(FramingError::BufferTooSmall);
        }

        let packet = SpacePacket::decode(&packet_bytes[..packet_len])
            .map_err(|_| FramingError::PacketError)?;

        let total_consumed = offset + 4 + 2 + packet_len;
        Ok((packet, total_consumed))
    }
}
