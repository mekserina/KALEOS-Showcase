// SPDX-License-Identifier: Apache-2.0 OR MIT

//! # CCSDS / ECSS-E-ST-70-41C CRC-16-CCITT Engine
//!
//! Provides a formal, zero-dependency, zero-alloc CRC-16 error detection engine
//! for Space Packet Protocol (CCSDS 133.0-B-1) and Packet Utilization Standard (ECSS PUS).
//!
//! Specification:
//! - Generator Polynomial: x^16 + x^12 + x^5 + 1 (0x1021)
//! - Initial Remainder: 0xFFFF
//! - Final XOR: 0x0000
//! - Bit Order: MSB-first (non-reflected)
//! - Test Vector: "123456789" -> 0x29B1

/// Generator polynomial for CCITT / CCSDS CRC-16.
pub const CRC16_CCSDS_POLY: u16 = 0x1021;

/// Initial remainder register value per CCSDS 133.0-B-1.
pub const CRC16_CCSDS_INIT: u16 = 0xFFFF;

/// Computes the CCSDS CRC-16 over a byte slice.
///
/// Guaranteed FPU-free, allocation-free, and bounded in O(N) operations.
pub const fn crc16_ccsd(data: &[u8]) -> u16 {
    let mut crc = CRC16_CCSDS_INIT;
    let mut i = 0;
    while i < data.len() {
        let byte = data[i];
        crc ^= (byte as u16) << 8;
        let mut bit = 0;
        while bit < 8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ CRC16_CCSDS_POLY;
            } else {
                crc <<= 1;
            }
            bit += 1;
        }
        i += 1;
    }
    crc
}

/// Updates an existing CRC-16 with additional bytes.
#[inline(always)]
pub const fn crc16_update(mut crc: u16, data: &[u8]) -> u16 {
    let mut i = 0;
    while i < data.len() {
        let byte = data[i];
        crc ^= (byte as u16) << 8;
        let mut bit = 0;
        while bit < 8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ CRC16_CCSDS_POLY;
            } else {
                crc <<= 1;
            }
            bit += 1;
        }
        i += 1;
    }
    crc
}

/// Verifies whether the CRC-16 appended to the end of a frame is valid.
///
/// Under standard CCSDS rules, running the CRC algorithm over the entire frame
/// including the 16-bit CRC checksum should yield a residual syndrome of 0x0000.
#[inline(always)]
pub fn verify_crc(frame_with_crc: &[u8]) -> bool {
    if frame_with_crc.len() < 2 {
        return false;
    }
    let data_len = frame_with_crc.len() - 2;
    let expected_crc = u16::from_be_bytes([frame_with_crc[data_len], frame_with_crc[data_len + 1]]);
    let calculated_crc = crc16_ccsd(&frame_with_crc[..data_len]);
    expected_crc == calculated_crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_standard_ccsds_test_vector() {
        // Standard ITU-T / CCSDS test vector: ASCII "123456789"
        let test_data = b"123456789";
        let crc = crc16_ccsd(test_data);
        assert_eq!(
            crc, 0x29B1,
            "CRC-16-CCITT standard test vector must yield 0x29B1"
        );
    }

    #[test]
    fn test_verify_crc_valid_and_corrupt() {
        let payload = b"KALEOS_FLATSAT_TELEMETRY";
        let crc = crc16_ccsd(payload);

        let mut frame = [0u8; 32];
        frame[..payload.len()].copy_from_slice(payload);
        frame[payload.len()..payload.len() + 2].copy_from_slice(&crc.to_be_bytes());

        let full_frame = &frame[..payload.len() + 2];
        assert!(verify_crc(full_frame), "Valid frame must pass CRC check");

        // Simulate cosmic ray bit flip (SEU)
        let mut corrupted = [0u8; 32];
        corrupted[..full_frame.len()].copy_from_slice(full_frame);
        corrupted[5] ^= 0x01; // flip single bit

        assert!(
            !verify_crc(&corrupted[..full_frame.len()]),
            "Corrupted frame must be rejected"
        );
    }
}
