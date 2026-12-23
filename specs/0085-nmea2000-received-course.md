# SPEC-0085: the course another device is steering, from NMEA 2000

- **Charter job:** Navigate, Monitor
- **Owner:** Sebastien
- **Decision records:** ADR-0013 (Records), ADR-0014

## User story

As a skipper with a plotter on the NMEA 2000 bus, I want the app to show the leg it is steering and how far
off the track we are, as it does for a plotter on NMEA 0183.

## The messages

The record and its rules are those of SPEC-0069. A sender is a connection and a device,
`nmea2000:<connection>:<address or NAME>`, and each PGN is a type of message of its own.

| PGN | What it says | Order, among NMEA 0183 types |
| --- | --- | --- |
| 129283 cross track error | the error and the side to steer (SPEC-0084) | as XTE: after RMB and APB, only since the leg began |
| 129284 navigation data | the leg: destination position; distance, bearing to the destination and method; bearing of the track; closing speed; arrived at the circle, the perpendicular | as RMB: it can say which leg |
| 129285 route and waypoints | nothing: it lists a plan, not what the boat does now (#257, #303) | none |

A 129283 whose mode is estimated, manual or simulator, or that says navigation is terminated, is void. A
bearing is kept with its reference, true or magnetic, and left out without one. The destination has no name
and there is no time to go (#303).

## Acceptance criteria

1. **Given** a 129284, **then** its parts of the table are in the course, in SI, with its source.
2. **Given** a 129283, **then** the error is that of SPEC-0084; alone it gives a course with only its error.
3. **Given** a void 129283 after a valid one, **then** the error is gone. The same for each mode that is not
   live and for a terminated navigation.
4. **Given** a gateway connection, **then** these messages give a course from their device, and 129285 gives
   none.
5. **Given** courses on several connections, NMEA 2000 or 0183, **then** the order of the connections picks
   the one shown (SPEC-0069, "Which sender").
6. **Given** an address claim that renames a device, **then** its course is taken out at once (SPEC-0081).
7. **Given** a gateway connection, **then** its place among the connections also decides for its AIS
   targets and for the own MMSI (SPEC-0066, SPEC-0072), and sending a course to it drops its courses.

## Design

`ingest::mapping::course::says_n2k` reads the typed message and `Mapper::course` names the sender.
`Gateway::receive` gives it as `Received::Course`. The store places an NMEA 2000 sender by its connection,
as it does an NMEA 0183 one; this also places NMEA 2000 AIS sources.

## Budgets

None new.

## Decisions

1. **A gateway connection's place now counts for everything the store orders by connection.** Before, an
   NMEA 2000 sender of a course, of AIS or of the own MMSI came after every NMEA 0183 one. So the order the
   user gave now holds, and two transponders on one bus share one own MMSI, the last sent, where both were
   marked before. Alternative: rank only courses, which keeps the user's order broken for AIS.
   Recommendation: one rule. Cost if wrong: one function.
2. **No name for the destination.** 129284 has a waypoint number only. Alternative: show the number as the
   name, which reads as a name the crew never gave. Recommendation: none. Cost if wrong: #303.
3. **A terminated navigation voids only the error.** 129284 does not say it, and a plotter that stops
   navigating stops sending it, so its leg ages out in 5 s. Alternative: drop the device's whole course.
   Recommendation: keep the messages independent. Cost if wrong: up to 5 s of an old leg.
4. **A 129283 that states no mode counts as live,** as an NMEA 0183 sentence without one. The reserved
   codes read the same, because the decoder does not tell them apart from "not available". Alternative:
   void them, which hides a sender that leaves the field empty. Cost if wrong: one condition.
5. **Closing speed as sent,** negative when moving away, as the NMEA 0183 WCV. Alternative: leave it out.
   Cost if wrong: one line.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 3 | `ingest::mapping::course::tests::nmea2000_*` | unit |
| 4 | `ingest::receive::tests::a_gateway_gives_the_course_of_its_device` | unit |
| 5 | `engine::inputs::tests::the_order_of_the_connections_picks_the_course_of_either_network`, `navcore::store::tests::a_device_on_an_addressed_connection_has_its_connections_place` | unit |
| 6 | `engine::inputs::tests::an_address_claim_takes_the_course_of_the_old_name_out` | unit |
| 7 | `engine::inputs::tests::a_gateway_*` | unit |

## Out of scope

- The destination's name and the time to go: #303.
- Importing the route of 129285: #303, #257.
