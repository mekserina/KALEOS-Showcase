// SPDX-License-Identifier: Apache-2.0 OR MIT

//! # ECSS-E-ST-70-41C Packet Utilization Standard (PUS) Header
//!
//! Provides service typing, routing, and time-tagging structures per the
//! European Space Agency (ESA) and international PUS standard.

/// Fixed size of the KALEOS standard PUS Secondary Header in bytes.
/// Layout: PUS Version (1B), Service Type (1B), Subtype (1B), Source/Dest ID (1B), Timestamp (8B).
pub const PUS_HEADER_SIZE: usize = 12;

/// PUS Standard Service Types (ECSS-E-ST-70-41C).
pub mod services {
    /// Service 1: Telecommand Request Verification
    pub const TC_VERIFICATION: u8 = 1;
    /// Service 3: Housekeeping & Diagnostic Data Reporting
    pub const HOUSEKEEPING: u8 = 3;
    /// Service 5: Event Reporting
    pub const EVENT_REPORTING: u8 = 5;
    /// Service 6: Memory Management (Upload/Download/Check)
    pub const MEMORY_MANAGEMENT: u8 = 6;
    /// Service 8: Function Management (Action Execution)
    pub const FUNCTION_MANAGEMENT: u8 = 8;
    /// Service 17: Connection Test Service (Ping / Pong)
    pub const TEST_SERVICE: u8 = 17;
}

/// Standard Service Subtypes.
pub mod subtypes {
    /// Subtype 1: Telecommand Accepted Successfully
    pub const TC_ACCEPT_SUCCESS: u8 = 1;
    /// Subtype 2: Telecommand Acceptance Failed
    pub const TC_ACCEPT_FAILURE: u8 = 2;
    /// Subtype 7: Telecommand Execution Completed Successfully
    pub const TC_EXEC_SUCCESS: u8 = 7;
    /// Subtype 8: Telecommand Execution Failed
    pub const TC_EXEC_FAILURE: u8 = 8;

    /// Subtype 25: Periodic Housekeeping Parameter Report
    pub const HK_REPORT: u8 = 25;

    /// Subtype 1: Informative Event Report TM(5,1)
    pub const EVENT_INFO: u8 = 1;
    /// Subtype 2: Warning Event Report TM(5,2)
    pub const EVENT_WARNING: u8 = 2;
    /// Subtype 4: Critical Anomaly Event Report TM(5,4)
    pub const EVENT_CRITICAL: u8 = 4;

    /// Subtype 1: Perform System Function / Command
    pub const PERFORM_FUNCTION: u8 = 1;

    /// Subtype 1: Connection Test / Ping Request
    pub const PING: u8 = 1;
    /// Subtype 2: Connection Test / Pong Response
    pub const PONG: u8 = 2;
}

/// ECSS PUS Secondary Header (12 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PusHeader {
    /// PUS Version Number (e.g. 1 or 2).
    pub version: u8,
    /// Service Type Identifier.
    pub service_type: u8,
    /// Service Subtype Identifier.
    pub service_subtype: u8,
    /// Source (for TM) or Destination (for TC) Identifier.
    pub app_id: u8,
    /// 64-bit Microsecond Time Tag (Mission Elapsed Time).
    pub timestamp_us: u64,
}

impl PusHeader {
    /// Creates a new PUS header with given service, subtype, and timestamp.
    #[inline(always)]
    pub const fn new(service: u8, subtype: u8, app_id: u8, timestamp_us: u64) -> Self {
        Self {
            version: 2, // PUS-C standard
            service_type: service,
            service_subtype: subtype,
            app_id,
            timestamp_us,
        }
    }

    /// Encodes the PUS header into a 12-byte buffer.
    pub fn encode(&self, dest: &mut [u8; PUS_HEADER_SIZE]) {
        dest[0] = self.version;
        dest[1] = self.service_type;
        dest[2] = self.service_subtype;
        dest[3] = self.app_id;
        dest[4..12].copy_from_slice(&self.timestamp_us.to_be_bytes());
    }

    /// Decodes a PUS header from a byte slice.
    pub fn decode(src: &[u8]) -> Result<Self, &'static str> {
        if src.len() < PUS_HEADER_SIZE {
            return Err("Buffer too short for PUS Header");
        }
        let version = src[0];
        let service_type = src[1];
        let service_subtype = src[2];
        let app_id = src[3];
        let timestamp_us = u64::from_be_bytes([
            src[4], src[5], src[6], src[7], src[8], src[9], src[10], src[11],
        ]);

        Ok(Self {
            version,
            service_type,
            service_subtype,
            app_id,
            timestamp_us,
        })
    }
}
