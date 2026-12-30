# SPEC-0069: The course another device is steering

- **Charter job:** Navigate, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013 (Records), ADR-0014

## User story

As a skipper with a plotter at the helm, I want the app to know the waypoint that the plotter is steering to, how far it is and how far
off the track we are, so that I can see it here too, always as the plotter's course and never as the app's own.

## Coverage goal

Where the sentences about a waypoint, a leg or a route go (#173). Each one either tells something about the **received course**, or is
listed below with where it goes instead.

## The received course

The store keeps, for each sender (a connection and a talker, `nmea0183:plotter:GP`), the last sentence of each type below, with the time it
was received. A reader gets a course put together from them, by the rules that follow. Units are SI.

| Part | From, the best first | Signal K, under `navigation.` |
| --- | --- | --- |
| **Leg:** destination name and position | RMB, APB, BWC, BWR | `courseRhumbline.nextPoint.position` |
| Origin name | RMB, BOD | none |
| **Range:** distance and bearings to the destination, true and magnetic, and the method | RMB, BWC, BWR, APB | `nextPoint.distance`, `bearingTrue`, `bearingMagnetic` |
| Cross-track error: distance and side to steer | RMB, APB, XTE | `courseRhumbline.crossTrackError` |
| Bearing of the track, true and magnetic | APB, BOD | `courseRhumbline.bearingTrackTrue`, `bearingTrackMagnetic` |
| Closing speed | RMB, WCV | `nextPoint.velocityMadeGood` |
| Time to go | ZTG | `nextPoint.timeToGo` |
| Heading to steer, true or magnetic | APB | none under these |
| Arrived, as the device says it: circle, perpendicular, or either (RMB does not say which) | APB, AAM, RMB | none |
| Arrival radius | AAM | none |
| Follows a route | WFM | none |

The **method** is great circle for BWC (`courseGreatCircle`), rhumb line for BWR (`courseRhumbline`) and not stated for the others.

## Rules

- **Fresh for 5 s,** as the position is (SPEC-0031). Only fresh sentences count. The limits for a time in the future are those of the store.
- **The leg comes from one sentence:** the best type that is fresh and has a destination name, a destination position, a range or a cross-track error.
  Without one there is no received course, except that an XTE alone gives a course with only its error.
- **Other sentences add only what they are known to say about that leg:**
  - one that has a field for the destination name must have the same name as the leg, and neither may be empty. Spaces at the ends do not count.
  - XTE and WFM have no such field. They count only when they were received after the leg began.
  - The leg began when the sentences of its type first had the present name and position. The same time holds for the sentences with a name, so nothing
    said about an old mark stays when the mark is moved.
- **A part comes from one sentence.** Distance and bearings are never put together from two, because one can be great circle and the other rhumb line.
- **Void.** A sentence that is void, or whose mode is not a live one (SPEC-0031, Mode), replaces the last one of its type and counts for nothing.
- **References are kept.** No magnetic bearing is made from a true one, or the other way round.
- **The side** of the cross-track error is the one to steer to, as sent. As one signed number it is that of Signal K: negative when the boat is left of
  the track and must steer right. An error with no side has no signed number.
- **Which sender.** A reader gets the first sender with a course, in the order of the connections, then of first arrival. A change away from a sender is
  made at once, and back to an earlier one after 5 s of course from it (SPEC-0006, criterion 9). Each change raises an event like that of a value. All
  senders can be listed.
- **Only for showing.** The engine never steers by it, raises no alarm from it, never takes it as its own course and never sends it on. The relaying
  of ADR-0013 is for measured values, and this is not one: sending it on would need a change to that record. An alarm from the arrival is for the alert
  manager (#127).
- **Not our own echo.** A connection on which the engine sends a course itself gives no received course, and what was received there before is dropped.
- **Limit.** At most 16 senders are kept; the one heard longest ago makes room. A sender not heard for 60 s is dropped.

## Where the other sentences go

| Sentence | Where | Why |
| --- | --- | --- |
| RTE, R00, WPL | received routes, which the user may take into the route library | they describe a plan, not what the boat does now |
| BWW, WNC | nowhere | bearing and distance between any two named waypoints, not said to be the active leg; APB and BOD have the bearing of the track |
| WDC, WDR | nowhere | distance to any named waypoint; RMB, BWC and BWR have it with the bearing |
| Time of BWC, BWR and ZTG | nowhere | the time of receipt is used (SPEC-0031, Decision 4) |

## Acceptance criteria

1. **Given** a valid RMB, APB, BWC, BWR or XTE alone, **then** the course has exactly the parts of the table that it fills, in SI, with its source and time. **Given**
   an RMB and a BOD, WCV, ZTG, AAM or WFM after it for the same waypoint, **then** theirs are added. Those five alone give no course.
2. **Given** a fresh RMB to `WPT1` and a BWC, WCV, ZTG or AAM for `WPT2`, **then** the course is what the RMB says, whatever the order.
3. **Given** an RMB to `WPT1` with a WCV for it, **when** an RMB without a name follows, **then** nothing of the first two is in the course. The same when the name
   stays and the position changes.
4. **Given** an XTE, then an RMB to a new destination without an error, **then** there is no error until the next XTE.
5. **Given** an RMB and an XTE with different errors, both sent every second, **then** the RMB's is given, and the XTE's when the RMB has no error.
6. **Given** a void RMB after a valid one, and a fresh APB, **then** the course is the APB's. The same for each mode that is not live.
7. **Given** a sentence received 5 s ago, **then** it counts, and just after that it does not.
8. **Given** an error of 100 m with "steer right", "steer left" and no side, **then** the signed number is -100, 100 and none.
9. **Given** an RMB without a distance and bearing, and a BWC and a BWR for its waypoint, **then** the distance and both bearings are the BWC's, marked as great
   circle.
10. **Given** two talkers on one connection with different destinations, **then** there are two courses and neither changes the other.
11. **Given** two connections, **then** the first one's course is given; when it stops, the second one's, with an event; and the first one's again 5 s after it is
    back. A pause shorter than 5 s changes nothing.
12. **Given** a connection on which the engine sends an RMB or an APB, **then** an RMB received there gives no course, also one received just before the engine began.
13. **Given** any sentences in any order at any times, **then** nothing panics, no more than 16 senders exist, and no part comes from a sentence that is not fresh
    (property test).
14. **Given** the engine binary and a log with an RMB, **then** it prints the received course, named as received, with its sender. A route output (#74) does not accept it
    as its input: it is a type of its own.
15. **Given** the recordings, **then** none of their sentences about a course gives one: they are empty (147 each of RMB, APB and AAM), void, or have only a
    status and an arrival flag (45 RMB).
16. **Given** a route sent in one or more RTE sentences, or an R00, and WPL sentences from the same talker on
    the same connection, **then** `engine-api` lists the route with its points in order, each with its
    position, and offers it as a route for the library.
17. **Given** a point of a received route whose position has not been said, or was said more than 10 minutes
    before or after the route, **then** the route is listed and not offered.
18. **Given** any received route, **then** the active course and the alerts are as before, and nothing is
    saved until a client creates the route in the library.
19. **Given** a connection that is removed, **then** its routes and positions go with it.
20. **Given** a sender that says it follows another route, sends an empty list, or does not say a followed
    route again for 10 minutes, **then** the earlier one is no longer marked as followed, and an empty list
    is not listed as a route.

## Received routes

RTE, R00 and WPL describe a plan of another device, not what the boat does. They are kept for the user
to take into the route library. A sender is a connection and a talker. A route with a `w` (working) mode,
and the R00 list, are the one the sender is following; the mark changes nothing here. A new `w` route
takes the mark from the sender's other named routes, an empty list from all of them, and the mark lapses
when the route is not said again for 10 minutes. A route is offered
(`route()`) only when every point has a position. At most 32 routes and 1024 positions are kept, the one
heard longest ago making room. Nothing is saved across a restart.

## Design

`navcore::received_course` has the last statements, and the rules. It knows no sentence: a statement carries its source, an order number for
each part, and whether its kind has a name field. `Store::apply_course(at, sender, statement)` writes, `Snapshot::received_course(now)` and
`Snapshot::received_courses(now)` read. `ingest::mapping::course` turns a sentence into a statement. Names are at most as long as a sentence.

## Budgets

`[store]` in `goals/budgets.toml`, unchanged. The benchmark of the store runs with one sender of ten sentence types a second, and the pull request reports the
figures.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **One record, not a path for each field.** The store chooses the best source for each path alone, so the name, distance and error could come from
   different legs. It also has no text values. Alternative: rows as in SPEC-0068. ADR-0013 (Records) says so for this and for AIS targets. A course has no quality field, because what is not live does not count
   at all. Cost if wrong: readers change.
2. **It is never the engine's course.** Alternative: follow the plotter when the app has no route. Then a device could change what the autopilot is told.
   Taking it over with a button can be added later. Cost if wrong: none.
3. **The best sentence decides the leg, and the others must agree by name.** Alternative: the newest sentence decides, which makes the display jump between
   two waypoints when a device also sends distances to others. A device that writes the name differently in two sentences loses the parts of the second
   one: missing, not wrong. Cost if wrong: one rule.
4. **No course from a connection that the engine sends one to.** Behind a multiplexer the engine would hear itself and show it as the plotter's. Alternatives:
   ignore the engine's talkers, which hides a plotter that uses `EC`; or compare with what was sent. The cost is a plotter not shown on such a connection,
   while the app itself is navigating. Cost if wrong: one rule.
5. **A talker is a sender.** Two devices behind one multiplexer are told apart only by it. Alternative: the connection alone, which mixes them. A device that uses two
   talkers for one leg appears twice, and the first is shown. Cost if wrong: one key.
6. **RMB before APB.** RMB has the position and the distance as well. Alternative: APB first, which is what an autopilot follows; both come from the same
   device and leg. Cost if wrong: one order.
7. **5 s, 60 s and 16 senders.** At 6 knots a boat moves 15 m in 5 s. 60 s is long enough to list a plotter that went silent, and 16 is more senders than a
   boat has. Alternative: 10 s, for devices that send every few seconds. Cost if wrong: three numbers.

8. **The first sender with anything is shown, also when it has only a cross-track error.** Alternative: prefer a sender with a waypoint, so that a GPS that sends
   only XTE does not hide a plotter behind it in the list. Then the shown sender would no longer follow the order that the user gave. All senders can be
   listed. Recommendation: as written until such a pair is seen. Cost if wrong: one condition.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 8 | `ingest::mapping::course::tests` | table-driven |
| 2 to 7, 9 to 11, 13 | `navcore::received_course::tests` | unit, property, manual clock |
| 12 | `engine::inputs::tests` | unit |
| 14 | `crates/engine/tests/binary.rs` | integration |
| 15 | `crates/ingest/tests/recordings.rs` | recorded data |
| 16 to 20 | `engine` `inputs::tests::received_routes` | unit |

## Out of scope

- Routes from NMEA 2000 (129285): SPEC-0085. A screen that offers a received route: #951.
- Alarms from the arrival: #127. Sending the engine's own course: #74.

## Sources

SPEC-0013 and SPEC-0015 for what each field means. The Signal K schema 1.8.6 for the paths and the sign of the cross-track error.
