# SPEC-0107: Actisense's binary formats on a connection

- **Charter job:** navigate, monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0023, ADR-0026, ADR-0030
- **Issue:** part of #82
- **Builds on:** SPEC-0096 (the NGT-1 stream), SPEC-0024 (fast packets), SPEC-0095 (recording)

## User story

As a sailor whose Actisense gateway sends one of its newer binary formats (a W2K-1 set to "N2K Actisense" or
to raw CAN), I want the engine to read it as it reads an NGT-1, without a converter in between and without
knowing which of the formats the gateway was set to.

## Behaviour

The connection format `ngt1` (SPEC-0096) becomes **`actisense-binary`**; the old name is not kept
(ADR-0030). Its frames are those of SPEC-0096: `DLE STX <bytes> <checksum> DLE ETX`, a doubled `DLE`
standing for one, all bytes adding up to zero modulo 256. The first byte is the command and says how the
rest reads. One connection takes all of them, frame by frame.

| Command | What | After the command |
| --- | --- | --- |
| `0x93`, `0x94` | a message received, sent (NGT-1) | as SPEC-0096 |
| `0xD0`, `0xD1` | a message received, sent ("N2K") | length (2 bytes, low first), destination, source, PGN specific byte, PDU format byte, a byte with the data page in bits 0 and 1 and the priority in bits 2 to 4, a control byte, a time (4 bytes), the data |
| `0x95`, `0x96` | a CAN frame received, sent (raw) | length (1 byte), a time (2 bytes), the CAN identifier (4 bytes, low first), 0 to 8 data bytes |

The length of `0xD0` counts every byte of the frame but the checksum. The length of `0x95` counts what is
between it and the checksum. The PGN of `0xD0` is the data page bits, the PDU format byte and, when that
byte is 240 or more, the PGN specific byte. A destination of 255 is everybody. The times are not used.

Any other command is the gateway talking about itself and gives nothing. A received CAN frame goes to the
connection's fast-packet assembler, as a Yacht Devices frame does.

## Acceptance criteria

1. **Given** a `0xD0` frame, **then** its message has the PGN, priority, source, destination and data of the
   frame; a PDU1 PGN's low byte is zero whatever the PGN specific byte says.
2. **Given** a `0x95` frame, **then** the frame of its identifier and data goes to the assembler: a single
   frame PGN is a message at once, and a fast packet PGN is a message when its last frame comes.
3. **Given** `0x93`, `0x95` and `0xD0` frames mixed on one connection, **then** each gives its message.
4. A `0x94`, `0x96` or `0xD1` frame is counted as transmitted and gives nothing; any other command is
   counted as status.
5. A wrong checksum or length, a CAN identifier above 29 bits, more than 8 data bytes in a `0x95` frame and
   more than 1785 in a `0xD0` frame are invalid. Nothing panics (fuzz targets `n2k_stream`, `record`).
6. **Given** a recording of the connection (SPEC-0095), **then** a `0x95` frame is written as the frame it
   is, and a `0xD0` message is split into frames as an NGT-1 message is.
   A message over 223 bytes is written as the transport protocol frames that join to it (SPEC-0192): an
   announcement, or a request to send to its one destination, then the data frames.
7. `format = "actisense-binary"` parses where `ngt1` did, and `ngt1` is an unknown format.
8. **Given** the public recordings of the `0x95` and `0xD0` streams, **then** every frame of them is read
   without an invalid one and they give positions.

## Design

No UI. `ingest::n2k::gateway::parse_actisense_binary` (pure) reads a frame. `Framing` and `GatewayFormat`
are renamed with the connection format. No new dependency.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One format for every binary command, named `actisense-binary`.** Alternative: keep `ngt1` and add
   `actisense-n2k` and `actisense-raw`. Trade-off: the command byte already says which layout a frame has,
   so three names only give a skipper three ways to be wrong, and each wrong one drops everything.
   SPEC-0096 named the format `ngt1` because the other layouts were not read; they are now. Cost if wrong:
   a rename.
2. **A frame marked sent is not delivered,** as for the other gateways (SPEC-0025, Decision 2). Cost if
   wrong: one match arm.
3. **A `0xD0` frame carries a message of up to 1785 bytes,** the most the transport protocol (SPEC-0192)
   joins; the gateway has already joined it. The frames of the Actisense binary formats are held up to 1800
   bytes, and text lines stay at 512. `0x93` frames stay at 223 bytes (SPEC-0096). Alternative: the extended
   transport protocol's 117 MiB, which no boat data is known to use. Cost if wrong: a longer message is
   counted and dropped.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1, 2, 4, 5 | `ingest::n2k::stream::tests` | unit |
| 3 | `ingest::n2k::stream::tests` | unit |
| 5 | `crates/ingest/fuzz` | fuzz |
| 6 | `ingest::record::tests` | unit |
| 7 | `engine::inputs::documents::tests` | table |
| 8 | `crates/ingest/tests/n2k_actisense.rs` (which takes over `n2k_ngt1.rs`) | integration |

## Out of scope

- Replaying binary files and Actisense `.ebl` logs (#82).
- Telling a gateway what to send, and sending (#74).

## Sources

- go-nmea-client (Apache-2.0), `actisense/binaryreader.go`: the commands and the `0x95` and `0xD0` layouts.
- Its recordings `actisense_rawactisense_20221028_10s.txt` (4760 `0x95` frames) and
  `actisense_n2kactisense.bin` (2022 `0xD0` frames), in `third-party-data/nmea2000`. All of both add up to
  zero, and every length holds. They show one difference from that reader: the last byte of a `0xD0` frame
  is a checksum, not data.
- **Resting on the one source:** the commands `0x96` and `0xD1`, and a `0xD0` frame addressed to one device
  (the recording has broadcasts only).
