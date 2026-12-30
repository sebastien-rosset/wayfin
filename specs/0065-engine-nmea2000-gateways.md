# SPEC-0065: The engine reads NMEA 2000 gateways

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026, ADR-0028
- **Issue:** #242
- **Builds on:** SPEC-0025 (gateway lines to messages), SPEC-0051 (connections), SPEC-0064 (messages to the store)

## User story

As a skipper whose instruments are on an NMEA 2000 bus behind a gateway, I want to name the gateway as a
connection and see its data, live and with its source, as I do for NMEA 0183.

## Connections

A connection document says its gateway's `format` (SPEC-0077).

| Format | Gateway |
| --- | --- |
| `ydraw` | Yacht Devices RAW |
| `actisense` | Actisense N2K ASCII |
| `ikonvert` | Digital Yacht iKonvert |
| `candump` | none: a `candump` recording (SPEC-0087) |

Without a format a connection is NMEA 0183, as before. Every kind takes a format. The speed of a serial gateway is
detected when it is not said (SPEC-0025, criteria 16 to 18), but an iKonvert or a `candump` connection
needs a fixed one. Each place of a TCP server has its own reader.

## Acceptance criteria

1. **Given** each kind with each format, **then** it parses to its settings; an unknown format, or a serial
   iKonvert or `candump` connection at `auto`, is refused with a message that names the file and the field.
2. `ingest::receive::Gateway` (pure) takes one line of one connection and gives the entries of
   `mapping::n2k::Mapper`. A line that completes no message (a part of a fast packet, a gateway's status or
   transmitted line) gives none and no rejection.
3. A line that is not UTF-8 is `NotText`; one that is not a good line of the format is `Invalid`; a message
   of a PGN with no rows is `Unsupported`; one with rows but no value is `NoValues`. Nothing panics
   (property test, fuzz target).
4. **Given** a TCP connection sending Yacht Devices lines, **then** within 1 s the store has the position,
   with source `nmea2000:<name>:<address>:129025` (the NAME for the address after its claim, SPEC-0081).
5. A fast packet (129029) over several lines reaches the store when its last frame arrives.
6. **Given** an NMEA 0183 connection and a gateway, **then** the 0183 position is selected and the gateway's
   takes over when it goes silent (SPEC-0064, criterion 5, through the pipeline).
7. **Given** the binary with a `log+ydraw:` connection, **then** it prints the position with its NMEA 2000
   source and exits after the log ends.

## Design

`ingest::receive::Gateway` holds one `GatewayReader` and one `Mapper`. `engine::inputs` uses the text framing
(SPEC-0025) for a gateway connection and counts its lines in the same `Status` as the others. No new
dependency.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The format is written in the argument, not detected.** Alternative: detect it from the first lines.
   Trade-off: detection saves the skipper one word, but a wrong guess drops everything in silence and a mixed
   feed has no single answer. Recommendation: written. Cost if wrong: detection can be added as one more
   format name.
2. **`kind+format`, not a kind for each pair.** Alternative: `ydraw=host:port` with the transport implied.
   Trade-off: gateways serve TCP, UDP and serial, so a format cannot imply one. Cost if wrong: the argument
   form changes; saved settings (#211) do not exist yet.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 | `engine::inputs::documents::tests` | table |
| 2, 3 | `ingest::receive::tests`, `crates/ingest/fuzz/fuzz_targets/receive_n2k.rs` | unit, property, fuzz |
| 4 | `crates/engine/tests/inputs.rs` | integration, loopback |
| 5, 6 | `engine::inputs::tests` | unit, manual clock |
| 7 | `crates/engine/tests/binary.rs` | integration |

## Out of scope

- Replaying a gateway log at its recorded speed: SPEC-0067.
- SocketCAN and the binary gateway formats: #82. Sending to the bus: #74.
- AIS targets from NMEA 2000: #212.

## Sources

The line formats are those of SPEC-0024, read from the manufacturers' public pages. No NMEA or IEC standard
was read (ADR-0026).
