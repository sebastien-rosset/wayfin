# SPEC-0069: The course another device is steering

- **Charter job:** Navigate, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014

## User story

As a skipper with a plotter at the helm, I want the app to know the waypoint that the plotter is steering to, how far it is and how far
off the track we are, so that I can see it here too, always as the plotter's course and never as the app's own.

## Coverage goal

Where the sentences about a waypoint, a leg or a route go (#173). Each one either fills the **received course**, or is listed below with where it
goes instead.

## The received course

One record for each sender: a connection and a talker (`nmea0183:plotter:GP`). Each field has the sentence that filled it and
the time it was received. Units are SI.

| Field | From, the best first | Signal K path (`navigation.courseRhumbline.`) |
| --- | --- | --- |
| Destination name | RMB, APB, BWC, BWR, BOD, AAM, WCV, ZTG, WDC, WDR | none |
| Origin name | RMB, BOD | none |
| Destination position | RMB, BWC, BWR | `nextPoint.position` |
| Distance to it | RMB, BWC, BWR, WDC, WDR | `nextPoint.distance` |
| Bearing to it, true | RMB, APB, BWC, BWR | `nextPoint.bearingTrue` |
| Bearing to it, magnetic | APB, BWC, BWR | `nextPoint.bearingMagnetic` |
| Closing speed | RMB, WCV | `nextPoint.velocityMadeGood` |
| Time to go | ZTG | `nextPoint.timeToGo` |
| Bearing of the track, true and magnetic | APB, BOD | `bearingTrackTrue`, `bearingTrackMagnetic` |
| Cross-track error: distance and side to steer | RMB, APB, XTE | `crossTrackError` |
| Heading to steer, true and magnetic | APB | none under this one |
| Arrived: circle entered, perpendicular passed | APB, AAM; RMB fills only the circle | none |
| Arrival radius | AAM | none |
| Follows a route | WFM | none |

## Rules

- **One leg at a time.** A sentence that names another destination than the record empties the record first. So the distance to one waypoint is never
  shown with the name of another. Names are compared as sent. A sentence that names none fills its fields in the record as it is.
- **Best sentence first.** A field that is fresh is replaced only by the same sentence type or a better one.
- **Fresh for 5 s**, as the position is (SPEC-0031). A field that is not fresh is not given as live.
- **Void.** A sentence that is void, or whose mode is not a live one (SPEC-0031, Mode), takes away the fields that its type had filled.
- **References are kept.** True and magnetic bearings are separate, and none is computed from the other.
- **The side** of the cross-track error is the one to steer to, as sent. Where it is given as one signed number, it is that of Signal K: negative when the
  boat is left of the track and must steer right. An error with no side has no signed number.
- **Which one.** The received course that a reader gets by default is that of the first connection, in the order of the settings, with a fresh
  field; on one connection, of the talker heard first. All of them can be listed, with their senders.
- **Only for showing.** The engine never steers by it, never compares it with its own course to raise an alarm, never takes it as its own
  course, and never sends it on, except as ADR-0013 allows for relayed values. The arrival flags are what the device says; an alarm from them
  is for the alert manager (#127).
- **Limit.** At most 16 senders are kept; the one heard longest ago makes room. A sender not heard for 60 s is dropped.

## Where the other sentences go

| Sentence | Where | Why |
| --- | --- | --- |
| RTE, R00, WPL | the route library, as an import the user accepts: #257 | they describe a plan, not what the boat does now |
| BWW, WNC | nowhere | bearing and distance between any two named waypoints, not said to be the active leg; the track bearing of APB and BOD has it |

## Acceptance criteria

1. **Given** a valid example of each sentence in the table, **then** it fills exactly its fields, in SI, with its source and time.
2. **Given** an RMB to `WPT1` and then a BWC to `WPT2`, **then** the record has only what the BWC said.
3. **Given** an RMB and an XTE with different errors, **then** the RMB's is given while it is fresh, then the XTE's.
4. **Given** a void RMB after a valid one, **then** the fields of the RMB are gone and those of an APB stay. The same holds for each mode that is not live.
5. **Given** a field filled 5 s ago, **then** it is fresh, and just after that it is not.
6. **Given** an error of 100 m with "steer right", "steer left" and no side, **then** the signed number is -100, 100 and none.
7. **Given** two talkers on one connection that name different destinations, **then** there are two records and neither empties the other.
8. **Given** two connections, **then** the course of the first is given while it has a fresh field, then that of the second.
9. **Given** an APB with a magnetic bearing, **then** there is no true bearing.
10. **Given** any sentences in any order at any times, **then** nothing panics, no more than 16 records exist, and no field is fresh that was received more than 5 s
    ago or in the future (property test).
11. **Given** the engine binary and a log with an RMB, **then** it prints one line for the received course, named as received and with its sender.
12. **Given** the recordings, which have 147 empty RMB, APB and AAM sentences, **then** they make no record with a fresh field.

## Design

`navcore::received_course` has the record, the report and the rules, and knows no sentence. `Store::apply_course(at, sender, report)`
writes, `Snapshot::received_course(now)` and `Snapshot::received_courses()` read. `ingest::mapping::course` turns a sentence into a report.
Text is owned and at most as long as a sentence.

## Budgets

`[store]` in `goals/budgets.toml`, unchanged. A boat has one or two such senders.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **One record, not a path for each field.** The store chooses the best source for each path alone, so the name, distance and error could come from
   different legs or devices. It also has no text values. This is the reasoning of SPEC-0066 for AIS targets, and the line that ADR-0013 needs
   for those should name this record too. Alternative: rows as in SPEC-0068. Cost if wrong: readers change.
2. **It is never the engine's course.** Alternative: follow the plotter automatically when the app has no route. Then a device could change what the
   autopilot is told. Taking it over with a button can be added later on top of the record. Cost if wrong: none.
3. **A talker is a sender.** Two devices behind one multiplexer are told apart only by it. A device that uses two talkers for one leg appears twice, and only
   the first is shown by default. Cost if wrong: one key.
4. **RMB before APB.** RMB has the position and the distance as well, so most fields come from one sentence. Cost if wrong: one order.
5. **60 s and 16 senders** are my choice: long enough to see that a plotter went silent, and more senders than any boat has. Cost if wrong: two numbers.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 6, 9 | `ingest::mapping::course::tests` | table-driven |
| 2 to 8, 10 | `navcore::received_course::tests` | unit, property, manual clock |
| 11 | `crates/engine/tests/binary.rs` | integration |
| 12 | `crates/ingest/tests/recordings.rs` | recorded data |

## Out of scope

- Routes and waypoints: #257. The same data from NMEA 2000: #259.
- Alarms from the arrival flags: #127. Sending the engine's own course: #74.

## Sources

SPEC-0013 and SPEC-0015 for what each field means. The Signal K schema 1.8.6 for the paths and the sign of the cross-track error.
