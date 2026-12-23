# SPEC-0088: NMEA 2000: the application data of binary AIS messages

- **Charter job:** Navigate, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026

## User story

As a skipper whose AIS receiver is on the NMEA 2000 bus, I want the weather, warnings and inland ship data that
it hears to be read as they are from a NMEA 0183 receiver, so that what the app knows does not depend on the
cable the receiver is on.

## Coverage goal

The four binary AIS PGNs of #291.

| PGN | AIS type | Read |
| --- | --- | --- |
| 129795 | 6, addressed | yes |
| 129797 | 8, broadcast | yes |
| 129814 | 25 | no, see Decision 2 |
| 129815 | 26 | no, see Decision 2 |

## Layout

From the database. Numbers are little-endian; the binary data is in the order of the AIS bits, the first bit
being the most significant bit of the first byte.

| Bytes, 129795 | Bytes, 129797 | Field |
| --- | --- | --- |
| 0 | 0 | message type (bits 0 to 5), repeat indicator (bits 6 and 7) |
| 1 to 4 | 1 to 4 | sender's MMSI |
| 5 | 5 | transceiver information (bits 1 to 5); in 129795, sequence number (bits 6 and 7) |
| 6 to 9 | | destination MMSI |
| 10 | | retransmit flag (bit 6) |
| 11, 12 | 6, 7 | number of bits of binary data |
| 13 on | 8 on | binary data: area code (10 bits), function (6 bits), then the application's data |

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` gives `AisBinary` for 129795 and 129797: the message type, repeat
   indicator, sender and transceiver information as the other AIS values of SPEC-0080 do, and for 129795 the
   sequence number, destination and retransmit flag. What is unknown or cut off is `None`, never zero.
2. `AisBinary::application` holds the area code, the function and the data after them, of exactly the number of
   bits the message states. **Given** a stated number that is unknown, under 16, or more than the bytes that
   follow, **then** there is no application data.
3. `AisBinary::content()` is what SPEC-0070 reads for those numbers and data, addressed for 129795 and broadcast
   for 129797. Reading is only done when asked, as for NMEA 0183.
4. **Given** the 129797 message of an inland ship in the public recordings, **then** `content()` is the inland
   ship of 200/10 with its European number, size, type and draught.
5. **Targets.** As from NMEA 0183 (SPEC-0066), a binary message says only that its sender is there: no position,
   name or other data. One without an MMSI says nothing, and one that the own transponder sends makes no target
   and gives no own MMSI.
6. 129814 and 129815 give no typed value.
7. No payload panics (property test and the `n2k_typed` fuzz target, which also calls `content()`).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A stated length that does not fit drops the application data.** Alternative: read the bytes that are
   there. Recommendation: drop it, because a stated length is the only check that the data is whole. Trade-off: part of a message can pass SPEC-0070's length rules and be shown with values missing or
   made of the wrong bits. In one public recording 245 messages state 128 bits and carry none. Cost if wrong:
   a sender that states too much is not read.
2. **129814 and 129815 are not read.** The database marks both layouts as incomplete: "Field lengths and types
   are inferred from the NMEA 3.002 field-name list and are unconfirmed", and no recording of ours has either.
   A layout off by a few bits can still give numbers in range, so a weather report could be made up.
   Alternative: read them as the database has them. Recommendation: wait for a recording (#291 records this).
   Cost if wrong: types 25 and 26 heard on the bus are not read; from NMEA 0183 they are.

## Design

No UI. `ingest::n2k::typed::ais_binary` reads the two payloads by hand, because their last field has a variable
length, which the generated tables do not describe.

## Budgets

None of `goals/budgets.toml` changes.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 4, 6, 7 | `ingest::n2k::typed::ais_binary::tests` | unit, property, recorded data |
| 5 | `ingest::mapping::ais::n2k::tests` | unit |
| 7 | the `n2k_typed` fuzz target | fuzz |

## Changes to existing tests

The lists of AIS PGNs that are not typed (the tests of SPEC-0045, 0046 and 0047) lose 129795 and 129797, which
are typed now. The recording
counts of typed messages (`crates/ingest/tests/n2k_recordings.rs`) rise by the binary messages of the canboat
samples: 4 in the quick run and 246 in the full one.

## Out of scope

- A place in the store and a way to show the data: #260.
- 129814 and 129815 (Decision 2), part of the NMEA 2000 coverage tracker #81.

## Sources

The vendored canboat 9.2.0 database. The order of the bits of the binary data: the recording
`third-party-data/nmea2000/canboat/samples/sample-single.raw.txt`, whose 129797 reads as 200/10 with a
consistent ship. The application messages: SPEC-0070.
