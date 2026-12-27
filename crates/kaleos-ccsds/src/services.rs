// SPDX-License-Identifier: Apache-2.0 OR MIT

//! # ECSS PUS Standard Services Implementation (PUS-C)
//!
//! Provides zero-alloc, formally verifiable data structures for core space mission services:
//! - **Service 1:** Request Verification (Acceptance / Execution Success & Failure)
//! - **Service 3:** Housekeeping & Diagnostic Reporting
//! - **Service 5:** Event Reporting
//! - **Service 8:** Function Management (On-Board Command & Control)
//! - **Service 17:** Test Service (Connection Verification Ping-Pong)

/// Error returned when encoding or decoding a PUS service payload fails.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ServiceCodecError {
    /// Provided buffer is too small for the service payload.
    BufferTooSmall,
    /// Encoded event severity byte does not match a valid `EventSeverity` discriminant.
    InvalidSeverity,
}

/// Error codes returned in Service 1 Failure reports.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[repr(u16)]
pub enum PusFailureCode {
    /// Telecommand packet failed CRC-16 verification.
    InvalidCrc = 0x0001,
    /// Telecommand APID is unknown or unauthorized.
    IllegalApid = 0x0002,
    /// Requested PUS service or subservice is not implemented.
    UnsupportedService = 0x0003,
    /// Command parameters length does not match expected schema.
    InvalidParamLength = 0x0004,
    /// Hardware execution failed (e.g. peripheral timeout or bus error).
    ExecutionError = 0x0005,
    /// Capability token authorization denied.
    PermissionDenied = 0x0006,
}

// ────────────────────────────────────────────────────────────────────────────
// PUS SERVICE 1: REQUEST VERIFICATION
// ────────────────────────────────────────────────────────────────────────────

/// Service 1 Telecommand Verification Reports.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Pus1VerificationReport {
    /// TM(1,1): Telecommand Acceptance Success
    AcceptanceSuccess {
        /// Target telecommand packet ID (version, type, sec hdr flag, APID)
        packet_id: u16,
        /// Target telecommand sequence count
        packet_seq_ctrl: u16,
    },
    /// TM(1,2): Telecommand Acceptance Failure
    AcceptanceFailure {
        /// Target telecommand packet ID
        packet_id: u16,
        /// Target telecommand sequence count
        packet_seq_ctrl: u16,
        /// Reason for acceptance rejection
        failure_code: PusFailureCode,
    },
    /// TM(1,7): Telecommand Execution Success
    ExecutionSuccess {
        /// Target telecommand packet ID
        packet_id: u16,
        /// Target telecommand sequence count
        packet_seq_ctrl: u16,
    },
    /// TM(1,8): Telecommand Execution Failure
    ExecutionFailure {
        /// Target telecommand packet ID
        packet_id: u16,
        /// Target telecommand sequence count
        packet_seq_ctrl: u16,
        /// Reason for execution failure
        failure_code: PusFailureCode,
    },
}

impl Pus1VerificationReport {
    /// Serializes the verification report payload into the provided buffer.
    pub fn encode(&self, dest: &mut [u8]) -> Result<usize, ServiceCodecError> {
        match self {
            Self::AcceptanceSuccess {
                packet_id,
                packet_seq_ctrl,
            }
            | Self::ExecutionSuccess {
                packet_id,
                packet_seq_ctrl,
            } => {
                if dest.len() < 4 {
                    return Err(ServiceCodecError::BufferTooSmall);
                }
                dest[0..2].copy_from_slice(&packet_id.to_be_bytes());
                dest[2..4].copy_from_slice(&packet_seq_ctrl.to_be_bytes());
                Ok(4)
            }
            Self::AcceptanceFailure {
                packet_id,
                packet_seq_ctrl,
                failure_code,
            }
            | Self::ExecutionFailure {
                packet_id,
                packet_seq_ctrl,
                failure_code,
            } => {
                if dest.len() < 6 {
                    return Err(ServiceCodecError::BufferTooSmall);
                }
                dest[0..2].copy_from_slice(&packet_id.to_be_bytes());
                dest[2..4].copy_from_slice(&packet_seq_ctrl.to_be_bytes());
                dest[4..6].copy_from_slice(&(*failure_code as u16).to_be_bytes());
                Ok(6)
            }
        }
    }
}

// ────────────────────────────────────────────────────────────────────────────
// PUS SERVICE 3: HOUSEKEEPING & DIAGNOSTIC REPORTING
// ────────────────────────────────────────────────────────────────────────────

/// TM(3,25): Comprehensive Housekeeping Telemetry Structure.
///
/// Pure integer arithmetic, zero-FPU compliant.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct HousekeepingReport {
    /// Monotonic system uptime in seconds.
    pub uptime_seconds: u32,
    /// System hardware ticks (CLO low 32 bits).
    pub hw_ticks: u32,
    /// Number of free 4KB physical buddy memory frames.
    pub free_ram_pages: u32,
    /// Number of active userland processes.
    pub active_tasks: u16,
    /// Count of watchdog kicks performed.
    pub watchdog_feed_count: u16,
    /// Core / SoC temperature in tenths of a degree Celsius (e.g. 425 = 42.5 C).
    pub temperature_celsius_x10: i16,
    /// IMU Acceleration X axis (milli-g).
    pub accel_x_mg: i16,
    /// IMU Acceleration Y axis (milli-g).
    pub accel_y_mg: i16,
    /// IMU Acceleration Z axis (milli-g).
    pub accel_z_mg: i16,
    /// System error counter.
    pub error_counter: u16,
}

impl HousekeepingReport {
    /// Wire payload size for TM(3,25) report in bytes.
    pub const PAYLOAD_SIZE: usize = 26;

    /// Serializes housekeeping metrics into wire format.
    pub fn encode(&self, dest: &mut [u8]) -> Result<usize, ServiceCodecError> {
        if dest.len() < Self::PAYLOAD_SIZE {
            return Err(ServiceCodecError::BufferTooSmall);
        }

        dest[0..4].copy_from_slice(&self.uptime_seconds.to_be_bytes());
        dest[4..8].copy_from_slice(&self.hw_ticks.to_be_bytes());
        dest[8..12].copy_from_slice(&self.free_ram_pages.to_be_bytes());
        dest[12..14].copy_from_slice(&self.active_tasks.to_be_bytes());
        dest[14..16].copy_from_slice(&self.watchdog_feed_count.to_be_bytes());
        dest[16..18].copy_from_slice(&self.temperature_celsius_x10.to_be_bytes());
        dest[18..20].copy_from_slice(&self.accel_x_mg.to_be_bytes());
        dest[20..22].copy_from_slice(&self.accel_y_mg.to_be_bytes());
        dest[22..24].copy_from_slice(&self.accel_z_mg.to_be_bytes());
        dest[24..26].copy_from_slice(&self.error_counter.to_be_bytes());

        Ok(Self::PAYLOAD_SIZE)
    }

    /// Deserializes wire bytes into a `HousekeepingReport`.
    pub fn decode(src: &[u8]) -> Result<Self, ServiceCodecError> {
        if src.len() < Self::PAYLOAD_SIZE {
            return Err(ServiceCodecError::BufferTooSmall);
        }

        Ok(Self {
            uptime_seconds: u32::from_be_bytes([src[0], src[1], src[2], src[3]]),
            hw_ticks: u32::from_be_bytes([src[4], src[5], src[6], src[7]]),
            free_ram_pages: u32::from_be_bytes([src[8], src[9], src[10], src[11]]),
            active_tasks: u16::from_be_bytes([src[12], src[13]]),
            watchdog_feed_count: u16::from_be_bytes([src[14], src[15]]),
            temperature_celsius_x10: i16::from_be_bytes([src[16], src[17]]),
            accel_x_mg: i16::from_be_bytes([src[18], src[19]]),
            accel_y_mg: i16::from_be_bytes([src[20], src[21]]),
            accel_z_mg: i16::from_be_bytes([src[22], src[23]]),
            error_counter: u16::from_be_bytes([src[24], src[25]]),
        })
    }
}

// ────────────────────────────────────────────────────────────────────────────
// PUS SERVICE 5: EVENT REPORTING
// ────────────────────────────────────────────────────────────────────────────

/// Event severity level per ECSS-E-ST-70-41C.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[repr(u8)]
pub enum EventSeverity {
    /// Informative / Progress event TM(5,1)
    Informative = 1,
    /// Warning event TM(5,2)
    Warning = 2,
    /// Critical anomaly alert TM(5,4)
    Critical = 4,
}

/// Standardized ECSS PUS Event Report structure.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct EventReport {
    /// Event Definition ID (e.g. 0x5001 = High Temp, 0x5002 = Panel Deployed)
    pub event_id: u16,
    /// Severity classification
    pub severity: EventSeverity,
    /// Auxiliary contextual telemetry parameter (e.g. raw temperature or state code)
    pub aux_data: u32,
}

impl EventReport {
    /// Wire payload size for TM(5,x) event report in bytes.
    pub const PAYLOAD_SIZE: usize = 7;

    /// Serializes event into wire format.
    pub fn encode(&self, dest: &mut [u8]) -> Result<usize, ServiceCodecError> {
        if dest.len() < Self::PAYLOAD_SIZE {
            return Err(ServiceCodecError::BufferTooSmall);
        }
        dest[0..2].copy_from_slice(&self.event_id.to_be_bytes());
        dest[2] = self.severity as u8;
        dest[3..7].copy_from_slice(&self.aux_data.to_be_bytes());
        Ok(Self::PAYLOAD_SIZE)
    }

    /// Deserializes event from wire format.
    pub fn decode(src: &[u8]) -> Result<Self, ServiceCodecError> {
        if src.len() < Self::PAYLOAD_SIZE {
            return Err(ServiceCodecError::BufferTooSmall);
        }
        let event_id = u16::from_be_bytes([src[0], src[1]]);
        let severity = match src[2] {
            1 => EventSeverity::Informative,
            2 => EventSeverity::Warning,
            4 => EventSeverity::Critical,
            _ => return Err(ServiceCodecError::InvalidSeverity),
        };
        let aux_data = u32::from_be_bytes([src[3], src[4], src[5], src[6]]);
        Ok(Self {
            event_id,
            severity,
            aux_data,
        })
    }
}

// ────────────────────────────────────────────────────────────────────────────
// PUS SERVICE 8: FUNCTION MANAGEMENT
// ────────────────────────────────────────────────────────────────────────────

/// Function identifiers for TC(8,1) commands.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[repr(u16)]
pub enum FunctionId {
    /// Soft system restart / reboot.
    SystemReboot = 0x0001,
    /// Kick / feed hardware watchdog.
    KickWatchdog = 0x0002,
    /// Sample SPI0 IMU sensors.
    SampleImu = 0x0003,
    /// Sample I2C1 temperature / power telemetry.
    SampleTemperature = 0x0004,
    /// Reset error diagnostic counters.
    ResetErrorCounters = 0x0005,
    /// Trigger solar panel burn-wire deployment mechanism.
    DeploySolarPanels = 0x0006,
    /// Force satellite into Safe Mode.
    ForceSafeMode = 0x0007,
    /// Resume nominal satellite operations.
    ResumeNominal = 0x0008,
    /// Trigger autonomous edge AI science computation.
    StartSciencePayload = 0x0009,
}

impl FunctionId {
    /// Resolves raw u16 to FunctionId.
    pub fn from_u16(val: u16) -> Option<Self> {
        match val {
            0x0001 => Some(Self::SystemReboot),
            0x0002 => Some(Self::KickWatchdog),
            0x0003 => Some(Self::SampleImu),
            0x0004 => Some(Self::SampleTemperature),
            0x0005 => Some(Self::ResetErrorCounters),
            0x0006 => Some(Self::DeploySolarPanels),
            0x0007 => Some(Self::ForceSafeMode),
            0x0008 => Some(Self::ResumeNominal),
            0x0009 => Some(Self::StartSciencePayload),
            _ => None,
        }
    }
}
