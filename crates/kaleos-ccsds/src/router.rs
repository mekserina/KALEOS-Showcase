// SPDX-License-Identifier: Apache-2.0 OR MIT

//! # ECSS PUS Telecommand & Telemetry Router
//!
//! Provides deterministic, zero-alloc packet routing, verification, and dispatching
//! adhering to ECSS-E-ST-70-41C.

use crate::packet::{PacketError, SpacePacket};
use crate::primary_header::{PacketType, PrimaryHeader};
use crate::pus::{PusHeader, PUS_HEADER_SIZE};
use crate::services::{FunctionId, HousekeepingReport, Pus1VerificationReport, PusFailureCode};

/// Abstract hardware and system execution callback hook for PUS service routing.
pub trait PusExecutionHook {
    /// Returns current system housekeeping metrics.
    fn get_housekeeping(&mut self) -> HousekeepingReport;

    /// Executes requested function management command.
    fn execute_function(&mut self, func: FunctionId) -> Result<(), PusFailureCode>;

    /// Returns current 64-bit monotonic microsecond timestamp.
    fn current_time_us(&self) -> u64;
}

/// Bounded, deterministic ECSS PUS router and telecommand dispatcher.
pub struct PusRouter {
    apid: u16,
    sequence_counter: u16,
}

impl PusRouter {
    /// Creates a new PUS router configured for a given subsystem APID.
    pub const fn new(apid: u16) -> Self {
        Self {
            apid,
            sequence_counter: 0,
        }
    }

    /// Increments and returns the next telemetry packet sequence count.
    fn next_seq(&mut self) -> u16 {
        let seq = self.sequence_counter;
        self.sequence_counter = self.sequence_counter.wrapping_add(1) & 0x3FFF;
        seq
    }

    /// Dispatches an incoming raw telecommand packet and writes resulting telemetry into `out_buf`.
    ///
    /// Returns the number of telemetry bytes written into `out_buf`.
    pub fn dispatch<H: PusExecutionHook>(
        &mut self,
        tc_raw: &[u8],
        hook: &mut H,
        out_buf: &mut [u8],
    ) -> Result<usize, PacketError> {
        // 1. Verify packet structure and CRC-16
        let packet = match SpacePacket::decode(tc_raw) {
            Ok(pkt) => pkt,
            Err(_) => {
                // If decoding fails completely, we cannot safely parse packet ID or sequence
                return Err(PacketError::InvalidPacket);
            }
        };

        // Ensure incoming packet is a Telecommand
        if packet.header.packet_type != PacketType::Telecommand {
            return Err(PacketError::InvalidPacket);
        }

        let tc_packet_id = u16::from_be_bytes([tc_raw[0], tc_raw[1]]);
        let tc_seq_ctrl = packet.header.seq_count;
        let time_us = hook.current_time_us();

        let pus = match packet.pus_header {
            Some(p) => p,
            None => {
                // Missing secondary header in PUS telecommand -> Reject with Acceptance Failure
                let rep = Pus1VerificationReport::AcceptanceFailure {
                    packet_id: tc_packet_id,
                    packet_seq_ctrl: tc_seq_ctrl,
                    failure_code: PusFailureCode::UnsupportedService,
                };
                return self.emit_pus1_report(rep, time_us, out_buf);
            }
        };

        // 2. Dispatch based on PUS Service
        match (pus.service_type, pus.service_subtype) {
            // ────────────────────────────────────────────────────────────────
            // SERVICE 17: TEST SERVICE
            // ────────────────────────────────────────────────────────────────
            (17, 1) => {
                // TC(17,1) Ping -> Return TM(17,2) Pong
                let seq = self.next_seq();
                let tm_prim = PrimaryHeader::new_telemetry(
                    self.apid,
                    seq,
                    (PUS_HEADER_SIZE + 2) as u16,
                    true,
                );
                let tm_pus = PusHeader::new(17, 2, pus.app_id, time_us);
                let tm_packet = SpacePacket::new(tm_prim, Some(tm_pus), &[]);
                tm_packet.encode(out_buf).map_err(PacketError::from)
            }

            // ────────────────────────────────────────────────────────────────
            // SERVICE 3: HOUSEKEEPING REPORTING
            // ────────────────────────────────────────────────────────────────
            (3, 25) => {
                // TC(3,25) One-shot Housekeeping Request -> Return TM(3,25)
                let hk = hook.get_housekeeping();
                let mut hk_buf = [0u8; HousekeepingReport::PAYLOAD_SIZE];
                hk.encode(&mut hk_buf)
                    .map_err(|_| PacketError::BufferTooSmall)?;

                let seq = self.next_seq();
                let len = (PUS_HEADER_SIZE + HousekeepingReport::PAYLOAD_SIZE + 2) as u16;
                let tm_prim = PrimaryHeader::new_telemetry(self.apid, seq, len, true);
                let tm_pus = PusHeader::new(3, 25, pus.app_id, time_us);
                let tm_packet = SpacePacket::new(tm_prim, Some(tm_pus), &hk_buf);
                tm_packet.encode(out_buf).map_err(PacketError::from)
            }

            // ────────────────────────────────────────────────────────────────
            // SERVICE 8: FUNCTION MANAGEMENT
            // ────────────────────────────────────────────────────────────────
            (8, 1) => {
                // TC(8,1) Perform Function
                if packet.payload.len() < 2 {
                    let rep = Pus1VerificationReport::ExecutionFailure {
                        packet_id: tc_packet_id,
                        packet_seq_ctrl: tc_seq_ctrl,
                        failure_code: PusFailureCode::InvalidParamLength,
                    };
                    return self.emit_pus1_report(rep, time_us, out_buf);
                }

                let raw_func_id = u16::from_be_bytes([packet.payload[0], packet.payload[1]]);
                let func = match FunctionId::from_u16(raw_func_id) {
                    Some(f) => f,
                    None => {
                        let rep = Pus1VerificationReport::ExecutionFailure {
                            packet_id: tc_packet_id,
                            packet_seq_ctrl: tc_seq_ctrl,
                            failure_code: PusFailureCode::UnsupportedService,
                        };
                        return self.emit_pus1_report(rep, time_us, out_buf);
                    }
                };

                match hook.execute_function(func) {
                    Ok(()) => {
                        let rep = Pus1VerificationReport::ExecutionSuccess {
                            packet_id: tc_packet_id,
                            packet_seq_ctrl: tc_seq_ctrl,
                        };
                        self.emit_pus1_report(rep, time_us, out_buf)
                    }
                    Err(code) => {
                        let rep = Pus1VerificationReport::ExecutionFailure {
                            packet_id: tc_packet_id,
                            packet_seq_ctrl: tc_seq_ctrl,
                            failure_code: code,
                        };
                        self.emit_pus1_report(rep, time_us, out_buf)
                    }
                }
            }

            // ────────────────────────────────────────────────────────────────
            // UNSUPPORTED SERVICE
            // ────────────────────────────────────────────────────────────────
            _ => {
                let rep = Pus1VerificationReport::AcceptanceFailure {
                    packet_id: tc_packet_id,
                    packet_seq_ctrl: tc_seq_ctrl,
                    failure_code: PusFailureCode::UnsupportedService,
                };
                self.emit_pus1_report(rep, time_us, out_buf)
            }
        }
    }

    /// Emits a Service 1 Verification report TM packet.
    fn emit_pus1_report(
        &mut self,
        report: Pus1VerificationReport,
        time_us: u64,
        out_buf: &mut [u8],
    ) -> Result<usize, PacketError> {
        let subtype = match report {
            Pus1VerificationReport::AcceptanceSuccess { .. } => 1,
            Pus1VerificationReport::AcceptanceFailure { .. } => 2,
            Pus1VerificationReport::ExecutionSuccess { .. } => 7,
            Pus1VerificationReport::ExecutionFailure { .. } => 8,
        };

        let mut actual_buf = [0u8; 6];
        let actual_len = report
            .encode(&mut actual_buf)
            .map_err(|_| PacketError::BufferTooSmall)?;

        let seq = self.next_seq();
        let total_data_len = (PUS_HEADER_SIZE + actual_len + 2) as u16;
        let prim = PrimaryHeader::new_telemetry(self.apid, seq, total_data_len, true);
        let pus = PusHeader::new(1, subtype, 0, time_us);
        let tm = SpacePacket::new(prim, Some(pus), &actual_buf[..actual_len]);
        tm.encode(out_buf).map_err(|_| PacketError::BufferTooSmall)
    }
}
