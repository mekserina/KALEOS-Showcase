#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""FlatSat UDP ground station for KALEOS `egse_service`.

Implements pure-stdlib CCSDS 133.0-B-1 primary headers, CRC-16-CCITT (0x1021,
init 0xFFFF), ASM 0x1ACFFC1D framing, and ECSS-E-ST-70-41C PUS-C headers /
HousekeepingReport matching `crates/kaleos-ccsds/src/` byte-for-byte.
"""

from __future__ import annotations

import argparse
import pathlib
import socket
import struct
import sys
import time
from dataclasses import dataclass

CCSDS_ASM = bytes([0x1A, 0xCF, 0xFC, 0x1D])
PRIMARY_HEADER_SIZE = 6
PUS_HEADER_SIZE = 12
CRC_SIZE = 2
HK_PAYLOAD_SIZE = 26

SVC_VERIFICATION = 1
SVC_HOUSEKEEPING = 3
SVC_FUNCTION = 8
SVC_TEST = 17

SUB_ACCEPT_FAIL = 2
SUB_EXEC_SUCCESS = 7
SUB_HK_REPORT = 25
SUB_PERFORM_FUNCTION = 1
SUB_PING = 1
SUB_PONG = 2

APID_OBC_HEALTH = 0x010
APID_WATCHDOG_TC = 0x020
FUNC_KICK_WATCHDOG = 0x0002
FAIL_UNSUPPORTED_SERVICE = 0x0003


def crc16_ccsd(data: bytes) -> int:
    crc = 0xFFFF
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            if crc & 0x8000:
                crc = ((crc << 1) ^ 0x1021) & 0xFFFF
            else:
                crc = (crc << 1) & 0xFFFF
    return crc


def encode_primary_header(
    packet_type: int,
    has_sec_hdr: bool,
    apid: int,
    seq_flags: int,
    seq_count: int,
    data_field_len: int,
) -> bytes:
    word0 = ((0 & 0x7) << 13) | ((packet_type & 0x1) << 12) | ((1 if has_sec_hdr else 0) << 11) | (apid & 0x7FF)
    word1 = ((seq_flags & 0x3) << 14) | (seq_count & 0x3FFF)
    data_len = max(0, data_field_len - 1) & 0xFFFF
    return struct.pack(">HHH", word0, word1, data_len)


def encode_pus_header(service: int, subtype: int, app_id: int, timestamp_us: int, version: int = 2) -> bytes:
    return struct.pack(">BBBBQ", version & 0xFF, service & 0xFF, subtype & 0xFF, app_id & 0xFF, timestamp_us & 0xFFFFFFFFFFFFFFFF)


def encode_tc_frame(apid: int, seq_count: int, service: int, subtype: int, payload: bytes = b"", app_id: int = 1, ts_us: int = 0) -> bytes:
    pus = encode_pus_header(service, subtype, app_id, ts_us)
    data_field_len = len(pus) + len(payload) + CRC_SIZE
    hdr = encode_primary_header(1, True, apid, 0b11, seq_count, data_field_len)
    body = hdr + pus + payload
    crc = crc16_ccsd(body)
    packet = body + struct.pack(">H", crc)
    return CCSDS_ASM + struct.pack(">H", len(packet)) + packet


@dataclass
class DecodedPacket:
    packet_type: int
    apid: int
    seq_count: int
    pus_service: int | None
    pus_subtype: int | None
    pus_timestamp_us: int | None
    payload: bytes


@dataclass
class HousekeepingReport:
    uptime_seconds: int
    hw_ticks: int
    free_ram_pages: int
    active_tasks: int
    watchdog_feed_count: int
    temperature_celsius_x10: int
    accel_x_mg: int
    accel_y_mg: int
    accel_z_mg: int
    error_counter: int

    @classmethod
    def decode(cls, data: bytes) -> "HousekeepingReport":
        if len(data) < HK_PAYLOAD_SIZE:
            raise ValueError(f"HK payload too short: {len(data)} < {HK_PAYLOAD_SIZE}")
        vals = struct.unpack(">IIIHHhhhhH", data[:HK_PAYLOAD_SIZE])
        return cls(*vals)


def decode_frame(raw: bytes) -> DecodedPacket:
    idx = raw.find(CCSDS_ASM)
    if idx < 0:
        raise ValueError("ASM not found")
    after_asm = raw[idx + len(CCSDS_ASM) :]
    if len(after_asm) < 2:
        raise ValueError("Length prefix missing")
    frame_pkt_len = struct.unpack(">H", after_asm[:2])[0]
    pkt = after_asm[2:]
    if len(pkt) < frame_pkt_len or frame_pkt_len < PRIMARY_HEADER_SIZE + CRC_SIZE:
        raise ValueError("Frame too short")
    pkt = pkt[:frame_pkt_len]
    w0, w1, dlen = struct.unpack(">HHH", pkt[:PRIMARY_HEADER_SIZE])
    total_len = PRIMARY_HEADER_SIZE + dlen + 1
    if len(pkt) < total_len:
        raise ValueError(f"Truncated packet: {len(pkt)} < {total_len}")
    pkt_slice = pkt[:total_len]
    if crc16_ccsd(pkt_slice[:-2]) != struct.unpack(">H", pkt_slice[-2:])[0]:
        raise ValueError("CRC mismatch")
    version = (w0 >> 13) & 0x7
    if version != 0:
        raise ValueError(f"Invalid version: {version}")
    packet_type = (w0 >> 12) & 0x1
    has_sec = bool((w0 >> 11) & 0x1)
    apid = w0 & 0x7FF
    seq_count = w1 & 0x3FFF
    body = pkt_slice[PRIMARY_HEADER_SIZE:-2]
    if has_sec:
        if len(body) < PUS_HEADER_SIZE:
            raise ValueError("PUS header truncated")
        _ver, svc, sub, _app, ts_us = struct.unpack(">BBBBQ", body[:PUS_HEADER_SIZE])
        return DecodedPacket(packet_type, apid, seq_count, svc, sub, ts_us, body[PUS_HEADER_SIZE:])
    return DecodedPacket(packet_type, apid, seq_count, None, None, None, body)


def percentile(sorted_vals: list[float], pct: float) -> float:
    if not sorted_vals:
        return 0.0
    idx = min(len(sorted_vals) - 1, int((len(sorted_vals) * pct) / 100.0))
    return sorted_vals[idx]


def self_test() -> int:
    assert crc16_ccsd(b"123456789") == 0x29B1, f"bad CRC: {crc16_ccsd(b'123456789'):#x}"
    frame = encode_tc_frame(APID_OBC_HEALTH, 42, SVC_TEST, SUB_PING, b"", ts_us=123456)
    pkt = decode_frame(b"\x00\xFF" + frame)
    assert pkt.packet_type == 1 and pkt.apid == APID_OBC_HEALTH and pkt.seq_count == 42
    assert pkt.pus_service == SVC_TEST and pkt.pus_subtype == SUB_PING and pkt.pus_timestamp_us == 123456
    # Verify CRC flip fails
    bad = bytearray(frame)
    bad[-1] ^= 0xFF
    try:
        decode_frame(bytes(bad))
        raise AssertionError("CRC flip should fail")
    except ValueError:
        pass
    # Verify HousekeepingReport 26-byte layout
    sample = struct.pack(">IIIHHhhhhH", 120, 4567, 1024, 12, 7, 425, 15, -12, 998, 3)
    assert len(sample) == HK_PAYLOAD_SIZE
    hk = HousekeepingReport.decode(sample)
    assert hk.uptime_seconds == 120 and hk.temperature_celsius_x10 == 425 and hk.watchdog_feed_count == 7 and hk.error_counter == 3
    print("[SELF-TEST] PASS (CRC-16-CCITT 0x29B1, ASM framing, PUS-C, HousekeepingReport 26B)")
    return 0


def send_and_recv(sock: socket.socket, addr: tuple[str, int], frame: bytes) -> tuple[DecodedPacket, float]:
    t0 = time.perf_counter_ns()
    sock.sendto(frame, addr)
    data, _ = sock.recvfrom(2048)
    dt_us = (time.perf_counter_ns() - t0) / 1000.0
    return decode_frame(data), dt_us


def run_live(host: str, port: int, out_path: pathlib.Path | None, timeout_s: float) -> int:
    lines: list[str] = []

    def emit(msg: str) -> None:
        print(msg, flush=True)
        lines.append(msg)

    addr = (host, port)
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.settimeout(timeout_s)
    emit(f"[FLATSAT-GS] Target={host}:{port} timeout={timeout_s:.2f}s")

    # Warm-up 1 ping (also triggers ARP resolution)
    warmup_ok = False
    for attempt in range(1, 6):
        try:
            pkt, rtt_us = send_and_recv(sock, addr, encode_tc_frame(APID_OBC_HEALTH, 0, SVC_TEST, SUB_PING, ts_us=attempt))
            if pkt.pus_service == SVC_TEST and pkt.pus_subtype == SUB_PONG:
                emit(f"[FLATSAT-GS] Link confirmed on attempt {attempt} (warmup RTT={rtt_us:.0f} us)")
                warmup_ok = True
                break
        except (OSError, ValueError):
            time.sleep(0.2)
    if not warmup_ok:
        emit("[FLATSAT-UDP] FAIL reason=no_response_on_warmup")
        sock.close()
        if out_path:
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        return 2

    # 1. Baseline Housekeeping
    hk0_pkt, _ = send_and_recv(sock, addr, encode_tc_frame(APID_OBC_HEALTH, 1, SVC_HOUSEKEEPING, SUB_HK_REPORT))
    hk0 = HousekeepingReport.decode(hk0_pkt.payload)
    emit(
        f"[FLATSAT-HK0] uptime={hk0.uptime_seconds}s temp={hk0.temperature_celsius_x10 / 10.0:.1f}C "
        f"wdog={hk0.watchdog_feed_count} err_cnt={hk0.error_counter}"
    )

    # 2. 100x TC(17,1) Ping -> TM(17,2)
    ping_ok = 0
    ping_lost = 0
    rtts_us: list[float] = []
    for seq in range(100):
        try:
            pkt, dt_us = send_and_recv(sock, addr, encode_tc_frame(APID_OBC_HEALTH, seq, SVC_TEST, SUB_PING, ts_us=1000 + seq))
            if pkt.pus_service == SVC_TEST and pkt.pus_subtype == SUB_PONG:
                ping_ok += 1
                rtts_us.append(dt_us)
            else:
                ping_lost += 1
        except (OSError, ValueError):
            ping_lost += 1
    rtts_us.sort()
    rtt_min = rtts_us[0] if rtts_us else 0.0
    rtt_p50 = percentile(rtts_us, 50)
    rtt_p95 = percentile(rtts_us, 95)
    rtt_p99 = percentile(rtts_us, 99)
    rtt_max = rtts_us[-1] if rtts_us else 0.0
    emit(
        f"[FLATSAT-PING] ok={ping_ok}/100 lost={ping_lost} "
        f"rtt_us(min={rtt_min:.0f},p50={rtt_p50:.0f},p95={rtt_p95:.0f},p99={rtt_p99:.0f},max={rtt_max:.0f})"
    )

    # 3. 10x TC(3,25) Housekeeping
    hk_ok = 0
    last_hk = hk0
    for seq in range(10):
        try:
            pkt, _ = send_and_recv(sock, addr, encode_tc_frame(APID_OBC_HEALTH, 200 + seq, SVC_HOUSEKEEPING, SUB_HK_REPORT))
            if pkt.pus_service == SVC_HOUSEKEEPING and pkt.pus_subtype == SUB_HK_REPORT:
                last_hk = HousekeepingReport.decode(pkt.payload)
                hk_ok += 1
        except (OSError, ValueError):
            pass
    emit(
        f"[FLATSAT-HK] ok={hk_ok}/10 uptime={last_hk.uptime_seconds}s "
        f"temp={last_hk.temperature_celsius_x10 / 10.0:.1f}C wdog={last_hk.watchdog_feed_count} err_cnt={last_hk.error_counter}"
    )

    # 4. 10x TC(8,1) KickWatchdog -> TM(1,7)
    wdog_ok = 0
    kick_payload = struct.pack(">H", FUNC_KICK_WATCHDOG)
    for seq in range(10):
        try:
            pkt, _ = send_and_recv(sock, addr, encode_tc_frame(APID_WATCHDOG_TC, 300 + seq, SVC_FUNCTION, SUB_PERFORM_FUNCTION, kick_payload))
            if pkt.pus_service == SVC_VERIFICATION and pkt.pus_subtype == SUB_EXEC_SUCCESS:
                wdog_ok += 1
        except (OSError, ValueError):
            pass
    hk_after_wdog_pkt, _ = send_and_recv(sock, addr, encode_tc_frame(APID_OBC_HEALTH, 350, SVC_HOUSEKEEPING, SUB_HK_REPORT))
    hk_after_wdog = HousekeepingReport.decode(hk_after_wdog_pkt.payload)
    wdog_delta = hk_after_wdog.watchdog_feed_count - hk0.watchdog_feed_count
    emit(f"[FLATSAT-WDOG] ok={wdog_ok}/10 wdog_delta={wdog_delta} (expected 10)")

    # 5. Fault injection: 5 CRC flip + 5 truncated + 5 bad ASM (expect silent drop + error_counter +15)
    #    + 5 invalid PUS service 255 (expect TM(1,2) UnsupportedService NACK)
    drop_timeout = 0.08
    sock.settimeout(drop_timeout)
    silent_dropped = 0
    fault_unexpected_reply = 0
    base_frame = encode_tc_frame(APID_OBC_HEALTH, 400, SVC_TEST, SUB_PING)

    faults: list[bytes] = []
    for i in range(5):
        f = bytearray(encode_tc_frame(APID_OBC_HEALTH, 400 + i, SVC_TEST, SUB_PING))
        f[-1] ^= 0xFF
        faults.append(bytes(f))
    for _ in range(5):
        faults.append(base_frame[:6])
    for i in range(5):
        faults.append(bytes([0xDE, 0xAD, 0xBE, 0xEF, 0x80 | i, 0x99, 0xAA, 0xBB, 0xCC, 0xDD]))

    for f in faults:
        sock.sendto(f, addr)
        try:
            sock.recvfrom(2048)
            fault_unexpected_reply += 1
        except socket.timeout:
            silent_dropped += 1

    sock.settimeout(timeout_s)
    tm12_nack_ok = 0
    for i in range(5):
        try:
            pkt, _ = send_and_recv(sock, addr, encode_tc_frame(APID_OBC_HEALTH, 500 + i, 255, 1))
            if pkt.pus_service == SVC_VERIFICATION and pkt.pus_subtype == SUB_ACCEPT_FAIL and len(pkt.payload) >= 6:
                code = struct.unpack(">H", pkt.payload[4:6])[0]
                if code == FAIL_UNSUPPORTED_SERVICE:
                    tm12_nack_ok += 1
        except (OSError, ValueError):
            pass

    hk_final_pkt, _ = send_and_recv(sock, addr, encode_tc_frame(APID_OBC_HEALTH, 600, SVC_HOUSEKEEPING, SUB_HK_REPORT))
    hk_final = HousekeepingReport.decode(hk_final_pkt.payload)
    err_delta = hk_final.error_counter - hk0.error_counter
    emit(
        f"[FLATSAT-FAULT] silent_dropped={silent_dropped}/15 unexpected_reply={fault_unexpected_reply} "
        f"err_delta={err_delta} (expected 15) tm12_nack={tm12_nack_ok}/5"
    )

    passed = (
        ping_ok == 100
        and hk_ok == 10
        and wdog_ok == 10
        and wdog_delta == 10
        and silent_dropped == 15
        and fault_unexpected_reply == 0
        and err_delta == 15
        and tm12_nack_ok == 5
    )
    verdict = "PASS" if passed else "FAIL"
    emit(
        f"[FLATSAT-UDP] {verdict} ping={ping_ok}/100 hk={hk_ok}/10 wdog={wdog_ok}/10(delta={wdog_delta}) "
        f"fault_drop={silent_dropped}/15(err_delta={err_delta}) tm12_nack={tm12_nack_ok}/5"
    )
    emit(
        f"[FLATSAT-UDP-CSV] host={host},port={port},ping_ok={ping_ok},ping_lost={ping_lost},"
        f"rtt_min_us={rtt_min:.0f},rtt_p50_us={rtt_p50:.0f},rtt_p95_us={rtt_p95:.0f},rtt_p99_us={rtt_p99:.0f},rtt_max_us={rtt_max:.0f},"
        f"hk_ok={hk_ok},wdog_ok={wdog_ok},wdog_delta={wdog_delta},fault_drop={silent_dropped},err_delta={err_delta},"
        f"tm12_nack={tm12_nack_ok},soc_temp_c={hk_final.temperature_celsius_x10 / 10.0:.1f},uptime_s={hk_final.uptime_seconds}"
    )

    sock.close()
    if out_path:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return 0 if passed else 1


def run_flood(
    host: str,
    port: int,
    duration_s: float,
    out_path: pathlib.Path | None,
    timeout_s: float,
) -> int:
    lines: list[str] = []

    def emit(msg: str) -> None:
        print(msg, flush=True)
        lines.append(msg)

    addr = (host, port)
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.settimeout(timeout_s)
    emit(f"[FLATSAT-FLOOD] Target={host}:{port} duration={duration_s:.2f}s timeout={timeout_s:.2f}s")

    # Warm-up 1 ping (also triggers ARP resolution)
    warmup_ok = False
    for attempt in range(1, 6):
        try:
            pkt, _ = send_and_recv(sock, addr, encode_tc_frame(APID_OBC_HEALTH, 0, SVC_TEST, SUB_PING, ts_us=attempt))
            if pkt.pus_service == SVC_TEST and pkt.pus_subtype == SUB_PONG:
                warmup_ok = True
                break
        except (OSError, ValueError):
            time.sleep(0.2)
    if not warmup_ok:
        emit("[FLATSAT-FLOOD] FAIL reason=no_response_on_warmup")
        sock.close()
        if out_path:
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        return 2

    sent = 0
    ok = 0
    lost = 0
    rtts_us: list[float] = []
    last_hk: HousekeepingReport | None = None
    t_start = time.perf_counter()
    deadline = t_start + duration_s
    seq = 0

    while time.perf_counter() < deadline:
        seq = (seq + 1) & 0x3FFF
        sent += 1
        is_hk = (sent % 20) == 0
        try:
            if is_hk:
                pkt, dt_us = send_and_recv(sock, addr, encode_tc_frame(APID_OBC_HEALTH, seq, SVC_HOUSEKEEPING, SUB_HK_REPORT))
                if pkt.pus_service == SVC_HOUSEKEEPING and pkt.pus_subtype == SUB_HK_REPORT:
                    last_hk = HousekeepingReport.decode(pkt.payload)
                    ok += 1
                    rtts_us.append(dt_us)
                else:
                    lost += 1
            else:
                pkt, dt_us = send_and_recv(sock, addr, encode_tc_frame(APID_OBC_HEALTH, seq, SVC_TEST, SUB_PING, ts_us=sent))
                if pkt.pus_service == SVC_TEST and pkt.pus_subtype == SUB_PONG:
                    ok += 1
                    rtts_us.append(dt_us)
                else:
                    lost += 1
        except (OSError, ValueError):
            lost += 1

    elapsed_s = max(time.perf_counter() - t_start, 1e-6)
    pps = ok / elapsed_s
    rtts_us.sort()
    rtt_min = rtts_us[0] if rtts_us else 0.0
    rtt_p50 = percentile(rtts_us, 50)
    rtt_p95 = percentile(rtts_us, 95)
    rtt_p99 = percentile(rtts_us, 99)
    rtt_max = rtts_us[-1] if rtts_us else 0.0
    temp_c = (last_hk.temperature_celsius_x10 / 10.0) if last_hk else 0.0
    uptime_s = last_hk.uptime_seconds if last_hk else 0
    loss_ratio = lost / max(sent, 1)
    verdict = "PASS" if (ok > 0 and loss_ratio < 0.01) else "FAIL"

    emit(
        f"[FLATSAT-FLOOD] {verdict} sent={sent} ok={ok} lost={lost} elapsed={elapsed_s:.2f}s pps={pps:.1f} "
        f"rtt_us(min={rtt_min:.0f},p50={rtt_p50:.0f},p95={rtt_p95:.0f},p99={rtt_p99:.0f},max={rtt_max:.0f}) "
        f"temp={temp_c:.1f}C uptime={uptime_s}s"
    )
    emit(
        f"[FLATSAT-FLOOD-CSV] host={host},port={port},duration_s={elapsed_s:.2f},sent={sent},ok={ok},lost={lost},"
        f"pps={pps:.1f},rtt_min_us={rtt_min:.0f},rtt_p50_us={rtt_p50:.0f},rtt_p95_us={rtt_p95:.0f},"
        f"rtt_p99_us={rtt_p99:.0f},rtt_max_us={rtt_max:.0f},soc_temp_c={temp_c:.1f},uptime_s={uptime_s}"
    )

    sock.close()
    if out_path:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return 0 if verdict == "PASS" else 1


def main() -> int:
    ap = argparse.ArgumentParser(description="KALEOS FlatSat UDP Ground Station")
    ap.add_argument("--self-test", action="store_true", help="Run offline codec self-test")
    ap.add_argument("--host", default="192.168.137.100", help="Target RPi4 IP address")
    ap.add_argument("--port", type=int, default=4010, help="Target EGSE UDP port")
    ap.add_argument("--timeout", type=float, default=1.0, help="UDP socket timeout (seconds)")
    ap.add_argument("--flood-sec", type=float, default=0.0, help="Run continuous UDP flood for N seconds")
    ap.add_argument("--out", type=pathlib.Path, default=None, help="Optional output log file")
    args = ap.parse_args()
    if args.self_test:
        return self_test()
    if args.flood_sec > 0.0:
        return run_flood(args.host, args.port, args.flood_sec, args.out, args.timeout)
    return run_live(args.host, args.port, args.out, args.timeout)


if __name__ == "__main__":
    sys.exit(main())
