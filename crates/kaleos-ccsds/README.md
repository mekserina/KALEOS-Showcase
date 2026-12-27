# kaleos-ccsds

Packets for talking to a spacecraft, in Rust without `std`, allocation or `unsafe`.

- CCSDS 133.0-B-1 space packets with CRC-16-CCITT
- Attached sync marker (`0x1ACFFC1D`) framing, with a decoder that finds frames in a noisy byte stream
- A subset of ECSS-E-ST-70-41C (PUS-C): verification, housekeeping, events, function management and test services
- NASA cFS message IDs and command headers
- An inter-satellite link header with a hop limit and a duplicate cache

## Example

[`examples/ping.rs`](examples/ping.rs) sends a ping through a noisy link and answers it:

```text
$ cargo run -p kaleos-ccsds --example ping
ground    sends TC(17,1), 26 bytes framed
satellite found a packet of 20 bytes after the noise
ground    receives TM(17,2) from APID 0x0030
satellite refuses the corrupted copy: Err(InvalidPacket)
```

## Checks

61 tests and 14 [Kani](https://github.com/model-checking/kani) harnesses run in CI on every push.

## Limits

- Only the PUS services listed above are implemented, and only in part.
- Grouped and segmented packets are not reassembled.
- The crate has not been used in flight and is not certified.

Licensed under Apache-2.0 or MIT, at your option.
