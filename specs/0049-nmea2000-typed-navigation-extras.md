# SPEC-0049: NMEA 2000: typed decoders for man overboard, time to mark, bearing between marks and position deltas

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew where a man overboard device says it is, how far and how long it is to the next
mark, and how the position changes between full fixes, I want these values from the bus as plain values with units
and references fixed, so that a position, a bearing or a time the sender does not have is never shown as zero, and
a course the sender marks as in error is never shown as a course.

## Coverage goal

Part of #81, thirteenth group. This spec stacks on SPEC-0048.

| PGN | Name | Value |
|---|---|---|
| 127233 | Man overboard notification (fast packet) | `ManOverboard` |
| 129301 | Navigation, route time to or from a mark (fast packet) | `TimeToMark` |
| 129302 | Bearing and distance between two marks (fast packet) | `BearingAndDistance` |
| 129027 | Position delta, rapid update | `PositionDelta` |
| 129028 | Altitude delta, rapid update | `AltitudeDelta` |

Reading a man overboard notification raises no alarm and starts no navigation: an alarm is the job of the alert
code (the safety rules), never of a decoder, and nothing here reaches an autopilot.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the five numbers (when
   `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **127233.** `ManOverboard { sid, emitter_id, status, activation_time, position_source, position_time, position,
   reference, course, speed, origin_mmsi, battery_low }`:
   - `status` a `MobStatus` of the four codes of the database (0 emitter activated, 1 manual button, 2 test mode,
     3 not active), `None` for any other; `position_source` a `MobPositionSource` (0 estimated by the vessel, 1
     reported by the emitter);
   - `activation_time` seconds since midnight UTC (from 0 up to but not including 86401), `position_time` a
     `UtcStamp` from the position date and time;
   - `position` a `Position` from the latitude and the longitude together, `None` when either is unknown or out of
     range; `speed` m/s; `course` an `Angle` from 0 up to a full turn, and, when the reference is "error" (2),
     `reference` and `course` are `None` (SPEC-0028 Decision 3);
   - `origin_mmsi` an `ais::Mmsi`; `battery_low` true for the database's "Low" (1), false for "Good" (0).
3. **129301.** `TimeToMark { sid, time_to_mark, mark_type, mark_id }`: `time_to_mark` seconds, signed as sent (the
   database names it "to or from"; the sign is not interpreted: Decision 1); `mark_type` a `MarkType` (0 collision,
   1 turning point, 2 reference, 3 wheelover, 4 waypoint), `None` for any other; `mark_id` as sent.
4. **129302.** `BearingAndDistance { sid, reference, mode, bearing, distance, origin_type, destination_type,
   origin_id, destination_id }`: `mode` the `BearingMode` of SPEC-0038; `bearing` an `Angle` from 0 up to a full turn,
   `None` (with `reference`) when the reference is "error"; `distance` metres, not negative; types and ids as for
   129301.
5. **129027.** `PositionDelta { sid, time_delta, latitude_delta, longitude_delta }`: `time_delta` seconds, not
   negative; the deltas `Angle`s, signed as sent (they are the change of latitude and longitude since the last full
   fix; adding them to a position is the consumer's job: Decision 2).
6. **129028.** `AltitudeDelta { sid, time_delta, method, reference, course, altitude_delta }`: `method` the
   `GnssMethod` of SPEC-0037; `reference` and `course` as for 127233 (the database calls the reference `direction`);
   `altitude_delta` metres, signed as sent.
7. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from a
   short payload, is `None`; never zero.
8. Values are checked against the vendored definitions: each test builds the payload from the database's bit layout
   (`pgn::definitions`).
9. The `n2k_typed` fuzz target covers the five numbers: every position is in range, every angle is within its range
   and every number is finite.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The sign of the time to mark is the database's and is not interpreted.** The database's name says "to or
   from"; which sign is which is not given in a form ADR-0026 allows relying on. Alternative: assume positive is
   "to". Trade-off: a wrong assumption would show "arrive in 5 min" for "left 5 min ago". Recommendation: as sent, and
   no head uses it before a captured log settles it (as for #184). Cost if wrong: a documented convention.
2. **The position deltas are separate `Angle`s and are not added to a position here.** `typed` is a function of one
   payload and has no last position. Alternative: none that fits the layer. Cost if wrong: none.
3. **A man overboard with a test status is a value like any other, not hidden.** A head must show a test as a test;
   hiding it would hide the emitter's own test button. Alternative: drop status 2. Trade-off: a consumer must read
   the status before it alarms; the alert code owns that rule. Cost if wrong: a filter.
4. **The man overboard battery is a boolean**, "low" or not (two codes in the database). Cost if wrong: an enum.
5. **Five PGNs in one pull request**, all navigation values of one payload each. Cost if wrong: split it.

## Design

No UI. `ingest::n2k::typed::navigation`, re-exported from `ingest::n2k::typed`: `ManOverboard`, `MobStatus`,
`MobPositionSource`, `TimeToMark`, `MarkType`, `BearingAndDistance`, `PositionDelta`, `AltitudeDelta` and one function
per PGN.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/navigation/tests.rs`: a payload built with `pgn::definitions` for each PGN; every code of the lookups and
the codes beyond them; every field's unknown, out-of-range and reserved values; the error reference; times, angles
and positions at their limits; short payloads; a loop over the five numbers for panics.

## Changes to existing tests

`typed/gnss/tests.rs` lists neighbours that are not typed, and 129028 is typed now; the list takes 129545 (GNSS RAIM output, still untyped)
in its place. The same assertion holds over numbers that remain untyped (a neighbour list that became wrong).

## Out of scope

- An alarm for a man overboard, and the use of the deltas: the alert code and a head, not a decoder.
- The rest of #81.

## Sources

The vendored canboat 9.2.0 database: the field layouts of 127233, 129301, 129302, 129027 and 129028 and the lookup
tables `MOB_STATUS`, `MOB_POSITION_SOURCE`, `LOW_BATTERY`, `MARK_TYPE`, `BEARING_MODE`, `GNS_METHOD` and
`DIRECTION_REFERENCE` (legal question in SPEC-0026 Decision 6). No NMEA standard was read or copied.
