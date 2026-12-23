# SPEC-0072: NMEA 2000 AIS targets

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0027

## User story

As a skipper whose AIS receiver is on the NMEA 2000 bus, I want the ships it hears to be targets like those of
a NMEA 0183 receiver, and my own boat not to appear as one of them.

## Rules

Each AIS message with a typed decoder fills a target by the rules of SPEC-0066 (groups, kinds, freshness,
several receivers), as the AIS message type that it carries:

| PGN | AIS type |
| --- | --- |
| 129038 | 1, 2, 3 |
| 129039 | 18 |
| 129040 | 19 |
| 129041 | 21 |
| 129793 | 4, or 11 when the message type says so |
| 129794 | 5 |
| 129809, 129810 | 24 A, 24 B |

- **Own vessel.** A message whose transceiver information says "VDL transmission" (channel A or B) or "own
  information not broadcast" is the own transponder's, as a VDO is: it makes no target. From 129038, 129039
  and 129040 its MMSI is taken as the own one. With the information unknown, the message is another station's.
- A message without an MMSI is ignored.
- **Size.** The bus gives length, beam and the offsets from the bow and starboard side. With all four, the
  four distances of the target are worked out, rounded to metres. With a length and a beam but no usable offset,
  the size is given as ITU-R M.1371 does for an unknown reference point: the distances to the bow and to port
  are 0. Otherwise there is no size.
- **ETA.** The date and time of the bus give month, day, hour and minute; the year is not kept.
- A carrier-sense flag that is unknown counts as not carrier-sense, which marks a fast ship stale sooner.
- The source of a target group is that of SPEC-0064: connection, address and PGN.

## Acceptance criteria

1. **Given** each PGN of the table, **then** the store is told the kind, motion, name, static, voyage and aid
   fields of its row, with the values of the payload.
2. **Given** each transceiver information value of an own transmission, **then** a position report gives the own
   MMSI and a static report gives nothing; **given** a reception or an unknown value, a target.
3. **Given** the sizes and ETAs of the rules, **then** they are as said.
4. **Given** a gateway log with AIS, **then** the engine prints the targets.
5. No payload panics (property test and fuzz target).

## Design

No UI. `ingest::mapping::ais::said_n2k` turns a message into what SPEC-0066 tells the store;
`ingest::receive::Gateway` gives it like the NMEA 0183 receiver does.

## Budgets

None of `goals/budgets.toml` changes: the store is told the same things as for NMEA 0183.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 3, 5 | `ingest::mapping::ais::n2k::tests` | unit, property |
| 4 | `crates/engine/tests/binary.rs` | integration |
| 5 | `crates/ingest/fuzz/fuzz_targets/n2k_map.rs` | fuzz |

## Out of scope

- AIS PGNs with no typed decoder (search-and-rescue aircraft, safety broadcasts, long range): #197.
- Communication state: #193.
- Names of the position fixing devices 9 and above: #258.

## Sources

The vendored canboat 9.2.0 database (fields, and the table `AIS_TRANSCEIVER`). ITU-R M.1371 as recorded in
SPEC-0066.
