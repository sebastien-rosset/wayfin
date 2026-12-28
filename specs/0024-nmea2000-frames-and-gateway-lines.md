# SPEC-0024: NMEA 2000: CAN identifiers, fast-packet reassembly and gateway lines

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0025, ADR-0026

## User story

As the navigation state, I want what a boat's NMEA 2000 network carries, as a gateway hands it over on
a TCP or UDP connection, turned into whole messages (a PGN, who sent it, who it is for, its payload
bytes), so that the decoding of each PGN (#81) has something to read, without any code downstream
knowing about CAN identifiers, fast packets or the gateways' formats.

## Coverage goal

Part of #82 (NMEA 2000 transports), reading only: output is #74. #81 (what a PGN means) comes after.
This spec covers the layer between the wire and the PGN: the 29-bit identifier, the reassembly of fast
packets, and three gateway formats that are text lines:

| Gateway | Format | What it gives |
|---|---|---|
| Yacht Devices (YDWG-02, YDEN, YDNR) | RAW | one CAN frame per line |
| Actisense (W2K-1, W2K-2) | N2K ASCII | one whole message per line |
| Digital Yacht iKonvert | `!PDGY` sentences | one whole message per sentence |

Not part of it, each with a reason on #82 (Out of scope): the binary formats ("N2K Actisense" and the
Actisense serial protocol, "N2K" mode of Yacht Devices; no format page read); `$PCDIN` and `$MXPGN`
sentences (no public manufacturer layout found); SocketCAN (needs a dependency and an ADR); wiring the
formats into `transport` (the framer starts a line only at `$` or `!`; SPEC-0025); address claiming and
the engine's own device identity (output, #74); the meaning of any PGN (#81).

## Scope

In `ingest::n2k` (new module, pure: time is an argument, nothing is read or written, nothing panics):

1. `CanId`, `Frame`, `Message`: the identifier and the two shapes a gateway delivers.
2. `FastPacketAssembler`: frames to whole messages.
3. `gateway`: `parse_yacht_devices_raw`, `parse_actisense_ascii`, `parse_ikonvert`, each one line to a
   frame or a message.
4. A fuzz target for the three line parsers and the assembler (ADR-0023).

Reading what other devices send. Nothing here transmits, and nothing reaches the autopilot or the alarms.

## Acceptance criteria

### The identifier

1. **Given** a number, **then** `CanId::new` accepts 0 to `0x1FFF_FFFF` (29 bits) and is `None` above.
2. **Given** an identifier, **then** `priority()` is bits 28 to 26, `pgn()` is bits 25 to 8 (18 bits,
   the reserved bit included), `source()` is bits 7 to 0. When the PDU format (bits 23 to 16) is below
   240 (PDU1, addressed), the PGN's low byte is the destination: `pgn()` has it cleared and
   `destination()` is `Some(it)`, 255 meaning every device. From 240 up (PDU2, broadcast) `pgn()` keeps
   the whole 18 bits and `destination()` is `None`.
   Examples: `0x15F80103` is priority 5, PGN 129025, source 3, no destination; `0x19F51323` is
   priority 6, PGN 128275, source 0x23; `0x18EEFF23` is priority 6, PGN 60928, source 0x23, destination
   255; `0x18EA0523` is priority 6, PGN 59904, source 0x23, destination 5.
3. **Given** a priority, a PGN, a source and a destination, **then** `CanId::from_parts` is the inverse:
   `None` for a priority above 7 or a PGN above `0x3FFFF`; for a PDU1 PGN the PGN's low byte must be 0
   and the destination defaults to 255 when `None`; for a PDU2 PGN a destination is refused (`None`
   result). For every identifier, `from_parts` of its own parts is the same identifier.
4. **Given** 0 to 8 data bytes, **then** `Frame::new(id, data)` keeps them; more than 8 is `None`.

### Fast packets

5. **Given** a PGN that the caller's function says is fast-packet, **then** its frames are reassembled:
   the first byte of every frame is a sequence number (top 3 bits) and a frame counter (low 5 bits); in
   the first frame (counter 0) the second byte is the total number of payload bytes, 1 to 223, and
   the payload starts at the third byte (up to 6 bytes); in the next frames (counter 1, 2, ...) the
   payload is bytes 2 to 8 (up to 7 bytes). The message completes when its total is reached; bytes
   after the total (the padding) are dropped.
6. **Given** a first frame whose total is 6 or less, **then** the message completes at once.
7. **Given** a PGN that is not fast-packet, **then** the frame is a complete message whose payload is
   its data as sent (no byte removed). The two PGNs of the transport protocol are the exception
   (SPEC-0192).
8. **Given** frames of different sources, PGNs or destinations interleaved, **then** each is
   reassembled by itself.
9. **Given** a first frame while a message of the same source, PGN and destination is open, **then**
   the open one is dropped (`restarted` counter) and the new one starts.
10. **Given** a frame whose counter is not the next one, whose sequence differs from the open
    message's, or that arrives with no message open (not a first frame), **then** it is rejected
    (`OutOfOrder` or `Orphan`), counted, and an open message of that key is dropped.
11. **Given** a first frame with fewer than 2 bytes, a total of 0 or above 223, or a frame that is not
    the last of its message and has fewer than 8 bytes, **then** it is rejected (`Invalid`), counted, and an open message
    of that key is dropped. The last frame may be shorter than 8 bytes.
12. **Bounds.** A message open for longer than `timeout` is dropped when the next frame arrives or at
    `expire(now)` (counted `expired`); at most `max_messages` are open at once, the oldest being
    dropped for a new one (counted `evicted`). Defaults: 1 s and 64.

### Gateway lines

13. **Yacht Devices RAW.** A line is `hh:mm:ss.ddd`, a space, `R` (received) or `T` (sent by the gateway
    for the application), a space, the identifier as 1 to 8 hex digits, then 1 to 8 data bytes as two hex digits each, separated by spaces, and an
    optional line end. The result is the time as the gateway gives it, the direction and the frame.
    `17:33:21.108 T 19F51323 01 02` is time 17:33:21.108, sent, PGN 128275, source 0x23, data 01 02.
    Anything else is an error: no data bytes, more than 8, an odd digit count, a letter other than `R`
    or `T`, an identifier above 29 bits, non-hex characters, a time with minutes or seconds above 59 or
    hours above 23.
14. **Actisense N2K ASCII.** A line is `A`, the time `hhmmss` with optional `.ddd`, a space, source (two hex
    digits), destination (two hex digits), priority (one hex digit, the top bit of the nibble ignored),
    a space, the PGN as five hex digits (the 18 low bits are the PGN), a space, the payload as hex
    digits (even count, whitespace between bytes ignored), then an optional line end. Anything after the payload that is
    not hex is ignored (the format says fields may be added). The result is a `Message`; the destination
    is `None` when it is 255. `A173321.107 23FF7 1F513 012F3070002F30709F` is source 0x23,
    destination none, priority 7, PGN 0x1F513 (128275), nine payload bytes, time 17:33:21.107. An
    odd digit count, no payload, a payload of more than 223 bytes, or a bad field is an error.
15. **iKonvert.** A line `!PDGY,<pgn>,<priority>,<source>,<destination>,<timer>,<data>` has the PGN in
    decimal (0 to 999999, and at most `0x3FFFF` to be a PGN), priority 0 to 7, source 0 to 251,
    destination 0 to 255 (255 is none), the gateway's timer in seconds with milliseconds (0 to 99999.999)
    and the payload in base64 (standard alphabet; padding accepted and not required). It gives a
    `Message` with the timer as its time (up to three decimals). A `!PDGY` sentence whose first field
    is a decimal number is a message and must be valid; any other `$PDGY` or `!PDGY` sentence (network
    status, acknowledgement, error, the transmit form) is `Other`, never an error. A line that is
    not a `PDGY` sentence is an error `NotThisFormat`. Fields out of range, bad base64 and a payload of more than 223 bytes are errors. The sentences carry no
    checksum; one that has `*hh` at the end is read with it removed and its value not checked.
16. **Every parser takes a `&str` of at most 512 bytes** (the framer's line limit); a longer line is
    `TooLong`.

### Quality

17. **Given** any bytes, **then** the identifier, the assembler and the three parsers never panic and
    keep their bounds (at most 64 messages of 223 bytes open). The fuzz target checks it (ADR-0023).
18. **Mutation score** of the new code is at least 0.85 (ADR-0025).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Reading first, as three small layers, and no wiring yet.** Alternative: also wire the formats into
   `transport` here. Trade-off: the framer starts a line only at `$` or `!`, so wiring changes its
   contract and the transport's events (SPEC-0020 and 0021), which is its own review; the formats
   and the reassembly are testable alone. Recommendation: this scope, wiring as SPEC-0025. Cost if
   wrong: none to this code.
2. **The PGN is the 18 bits, reserved bit included.** The sources describe the PGN as bits 25 to 8
   and the standard keeps the bit as reserved. Alternative: 17 bits and drop the reserved bit.
   Trade-off: a device that sets it would send a PGN no table knows; the 18-bit value shows it instead
   of hiding it. Recommendation: 18 bits. Cost if wrong: a mask.
3. **Which PGNs are fast-packet is the caller's input.** It is a property of each PGN in the
   definitions (#81), not of its number (the reserved ranges say only whether a range is fast or
   single; the standardised PGNs from 126976 up are per PGN). Alternative: put a list in the
   assembler now. Trade-off: a list typed from memory would be a guess (ADR-0026); the table
   generated from the vendored definitions in #81 is the source, and until then a caller passes a
   function. Recommendation: a function argument. Cost if wrong: one constructor change.
4. **The byte after the counter in a first frame is the number of bytes.** The sources differ on one
   point: a code comment of one library says "number of frames"; the vendors' pages and two
   independent notes say bytes, and a count of frames could not reach 223 (6 + 31 × 7). Recommendation:
   bytes. Cost if wrong: one line.
5. **Limits: 223 bytes, 64 open messages, 1 s.** 223 is the format's (6 + 31 × 7). 64 open messages
   bound memory at 14 KiB and exceed the number of devices on one network (the standard allows 252
   addresses, a boat has 5 to 30 senders of fast packets). The 1 s timeout is mine: the frames of a message are sent
   back to back, tens of milliseconds, and a message older than a second will not complete; no source
   states a value. Recommendation: as written, tunable by the caller. What happens as the code grows: the bound is per
   assembler; one per input (as for SPEC-0014).
6. **A frame outside the sequence drops the open message.** Alternative: ignore the stray frame and keep
   waiting. Trade-off: a stray frame means a lost or reordered frame, and joining around it would
   produce a message with a hole; dropping shows the fault in a counter. Recommendation: drop. Cost if
   wrong: a changed match arm, and a counter that rises on noisy networks.
7. **Times are kept as the gateway gives them.** A Yacht Devices time is UTC if the gateway has the time
   and time since start otherwise (the manual says so, with no flag), an iKonvert timer is its own
   uptime. Alternative: refuse them or turn them into UTC. Trade-off: the consumer decides what the
   store's arrival time is (SPEC-0006); the layer should not claim more than the wire says.
   Recommendation: pass through. Cost if wrong: one conversion later.

## Design

No UI. The types live in `ingest::n2k`.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/tests.rs`, `n2k/fast/tests.rs`, `n2k/gateway/tests.rs`. The identifier examples are cross-checked: the
Yacht Devices example identifier `19F51323` and the Actisense example line (`23FF7 1F513`) name the
same PGN (128275) and source (0x23), which two vendors' pages give independently. Fast packets are built by a small
encoder in the tests that follows the layout of criterion 5, so the assembler is checked against the
layout and not against itself. No real capture was available; #82 asks for one.

## Out of scope

Each item links to a deferred issue; none is dropped.

- Binary gateway formats, `$PCDIN` and `$MXPGN`, SocketCAN, wiring into `transport`, address claiming:
  #82.
- What a PGN means: #81.
- Output: #74 and #150.

## Sources

Public references only (ADR-0026); the NMEA 2000 standard was not consulted.

- The 29-bit identifier (priority, PGN and its PDU1 and PDU2 forms, source) and the PGN ranges: the
  canboat project's documentation (canboat.github.io), and the same split as a worked example in a
  public note on NMEA 2000 and CAN (`0x15F80103` is priority 5, PGN 129025, source 3).
- Fast packets: the canboat project's documentation, the Systems-by-SBG sbgECom page on the fast-packet
  protocol (the first byte holds a sequence counter and a frame counter; the second byte of the first
  frame is the total size), and the go-nmea-client package documentation (6 bytes in the first frame,
  7 in the next, at most 223 bytes in all, a 3-bit message counter and a 5-bit frame counter).
- Yacht Devices RAW: "NMEA 2000 Wi-Fi Gateway YDWG-02" user manual, Appendix E (line layout, `R` and `T`,
  the examples). The manual says the lines carry 1 to 8 data bytes.
- Actisense N2K ASCII: the Actisense knowledge base page "NMEA 2000 ASCII Output format" (the template, the
  fields, the example).
- iKonvert: Digital Yacht's iKonvert wiki, "Serial Protocol" (the `!PDGY` layout, the status sentence,
  no checksum).
- **Resting on one source:** the Yacht Devices time and the iKonvert timer semantics; the 8-byte lines of
  the RAW format (the manual's text, no capture); base64 padding in iKonvert (the page does not say, so
  both are accepted).
