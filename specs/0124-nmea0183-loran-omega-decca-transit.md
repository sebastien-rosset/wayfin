# SPEC-0124: NMEA 0183: Loran-C, Omega, Decca and TRANSIT sentences (GLC, LCD, OLN, DCN, GXA)

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0026

## User story

As a skipper with an old position receiver still on the network, I want what it sends read, so that it is
not reported as unknown.

## Coverage goal

Part of #80.

## Acceptance criteria

1. **Given** a GLC, **then** the group repetition interval (sent in tens of microseconds), the master arrival
   time and five time differences are read in seconds, each with its status letter as sent. A negative time
   is `OutOfRange`.
2. **Given** an LCD, **then** the group repetition interval is read in seconds, and the master's signal to
   noise ratio and envelope difference and five pairs of numbers as sent.
3. **Given** an OLN, **then** three Omega pairs are read, each with its name and two numbers as sent.
4. **Given** a DCN, **then** the chain, the red, green and purple lines of position (zone, line, master
   status, navigation use), the position uncertainty (metres, from nautical miles) and the fix basis (1 to 3)
   are read. A status that is not `A` or `V`, another unit or another basis is rejected.
5. **Given** a GXA, **then** time, position, waypoint and satellite number are read.
6. **Given** any input, **then** nothing panics, and the fuzz target `nmea0183_parse` covers all five.

## Decisions

1. **The values are read and go nowhere.** Nothing puts them in the store, so none can be shown as a live
   fix. GXA's position is from a satellite system that has been switched off.
2. **Status letters and numbers with no published meaning or unit are kept as sent.**
3. **These are decoded rather than recorded as not supported.** The systems are gone or nearly gone, but
   the layouts are public and an old or simulated source can still send them.

## Design

No UI. `nmea0183::parse` gains `Glc`, `Lcd`, `Oln`, `Dcn`, `Gxa`.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Tests

| Criterion | Test (`nmea0183::parse::tests::loran::`) | Kind |
| --- | --- | --- |
| 1 | `glc_gives_seconds_and_keeps_the_status_letters` | unit |
| 2, 3 | `lcd_and_oln_numbers_are_as_sent` | unit |
| 4 | `dcn_reads_three_lines_of_position` | unit |
| 5 | `gxa_reads_a_transit_position` | unit |
| 6 | the existing table tests over `SUPPORTED` | unit |

## Existing test changes

`recorded_sentences_decode_or_are_rejected_for_a_known_reason` counts what the public recordings hold: 146
GLC sentences (one receiver that sends only its repetition interval) move from not decoded to decoded.

## Out of scope

- Storing or showing any of it: #469.

## Sources

Public references only (ADR-0026). No GPL code was read.

- gpsd's NMEA reference (`NMEA.adoc`, BSD-2-Clause): all five. Its field list for GXA swaps the hemisphere
  descriptions; the usual order is read. Its LCD layout names signal status fields that it shows as numbers;
  they are read as numbers. It calls the first of each pair a time
  difference in microseconds, which three digits do not fit, so no unit is assumed.
