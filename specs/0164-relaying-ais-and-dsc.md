# SPEC-0164: Relaying AIS reports and received DSC calls

- **Charter job:** Navigate (and Monitor)
- **Issue:** #595 (part of #497)
- **Decision records:** ADR-0013 (rule 7), ADR-0035
- **Builds on:** SPEC-0160 (relaying values), SPEC-0162 (records as statements), SPEC-0149

## User story

As a sailor whose AIS receiver is on NMEA 0183 and whose plotter is on NMEA 2000 (or the other way
round), I want the app to pass ships and distress calls across, when I say so, without inventing or
repeating anything.

## The field

`relay` (SPEC-0160) takes two more names: `ais` and `dsc`. Signal K is SPEC-0165.

## What is written

The engine writes from what it decoded. AIS goes as `!AIVDM` (the talker displays take) or as PGNs;
DSC as `$ECDSC` and `$ECDSE`, or PGN 129808.

| Report | AIS message | PGN |
| --- | --- | --- |
| Class A position | 1 | 129038 |
| Class B position | 18 | 129039 |
| Class B extended | 19 | 129040 |
| Base station, answer to a UTC request | 4, 11 | 129793 |
| Search and rescue aircraft | 9 | 129798 |
| Aid to navigation | 21 | 129041 |
| Long range | 27 | 129813 |
| Class A static and voyage | 5 | 129794 |
| Class B static, parts A and B | 24 | 129809, 129810 |
| Safety text, addressed or broadcast, and a beacon's state | 12, 14 | 129801, 129802 |

NMEA 2000 input also raises DSC calls: PGN 129808 is read as the sentences are.

## Acceptance criteria

1. **Given** no `ais` or `dsc` in `relay`, **then** nothing of that kind is written.
2. **Given** `ais` and a report from another connection, **then** it is written at the next tick in the
   message of the table, and reads back to the same report apart from what is listed below.
3. **Given** the same report again within 5 s (a second receiver), **then** it is not written again.
   Nothing is written on a timer, and no predicted position is ever written.
4. **Given** a report heard on the target or a connection that hears it, **then** it is not written there,
   and what comes back within 3 s of writing is not taken. Nothing goes from NMEA 2000 to NMEA 2000.
5. **Given** a report of the own vessel, **then** it is not relayed.
6. **Given** `dsc` and a call a radio reports, **then** it is written once for each time the radio reports
   it, its expansion included; a call that has no format the engine knows is not written.
7. **Given** a connection that has given a call, **then** no call is written to it: it is a radio.
8. **Given** a call written as PGN 129808, **then** reading it gives the same call, and a distress alert
   that names its sender is not read as cancelled.
9. **Given** a log being played, or a report older than 2 s, **then** nothing is written.
10. No input makes a writer panic (fuzz target `relay_records`).
11. **Given** a distress alert whose position is not in WGS 84, **when** it is written as sentences, **then**
    a `DSE` data set 01 names the datum, whether or not the expansion with a finer position has come.

## What is not carried

| Not carried | Why |
| --- | --- |
| AIS areas, moving aids and type 28 aids | no message of the other side carries them; the aid's point alone would mislead |
| AIS binary messages (6, 8, 25, 26), interrogations, acknowledgements, management | not records of the engine |
| AIS repeat indicator, RAIM, radio state, positioning device, AIS version, DTE, vendor and unit of 24B, date and time of a base station | not kept; sent as not available or neutral |
| Class B unit flags | not kept; sent as off |
| Arrival month and day in PGN 129794 | the bus wants a date with a year, AIS has none |
| Position and time of a DSC call that is not a distress alert, in sentences | those fields mean a frequency and a number there |
| The datum of a position that is not WGS 84, to NMEA 2000 | the engine reads no datum from PGN 129808 yet (#944); the position is sent, as it is worth more than its few tens or hundreds of metres |
| A distress alert's cancellation, to NMEA 2000 | it would read as a new alert |
| DSC channel, telephone number, second telecommand | not kept |

No silence caution: ships and calls come when they come.

## Decisions

Ordered by cost of changing later.

1. **AIS sentences are `!AIVDM`.** ADR-0013 rule 3 says never to impersonate a sensor, but displays ignore
   AIS under another talker, so the letter of the rule would make this useless. The engine claims no
   station: each sentence carries the sender's own MMSI. The other choice is `!ECVDM`, which few devices
   read. Cost if wrong: a display cannot tell a relayed report from a received one.
2. **5 s as "the same report".** Two receivers hear one transmission within milliseconds; a station
   repeats at 2 s at the fastest only with a changed position. Cost if wrong: an unchanged report is
   passed on less often than it comes.
3. **A connection that gave a call is a radio.** The engine cannot ask. Cost if wrong: a multiplexer that
   carries a radio and a plotter on one connection gets no calls.
4. **The DSE goes with the second `DSC`** when the expansion arrives, so a distress is not held back.
5. **The datum is written with "another source" (08) and no dilution of precision**, since the engine does
   not keep where the radio's position came from. Code 00 says the position is invalid, which it is not.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 2, 6, 8, 9, 11 | `ingest` `output::records::tests` | unit |
| 1, 3 to 7 | `engine` `inputs::relay::tests` | unit |
| 10 | `crates/ingest/fuzz/fuzz_targets/relay_records.rs` | fuzz |

## Out of scope

Signal K (SPEC-0165), routes and waypoints (ADR-0013 rule 7 forbids them).
