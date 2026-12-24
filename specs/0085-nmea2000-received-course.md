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
| 129285 route and waypoints | nothing of its own: it lists a plan, not what the boat does now (#257). Its names are kept for 129284 (criterion 8) | none |

A 129283 whose mode is estimated, manual or simulator, or that says navigation is terminated, is void. A
bearing is kept with its reference, true or magnetic, and left out without one.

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

8. **Given** a 129285 from a device and then a 129284 from the same device, **then** the destination has the
   name that the list gives the 129284's destination waypoint number, only when the listed position of that
   waypoint is within 100 m of the position in the 129284. Otherwise it has no name. A name is kept up to
   2048 waypoints a device, and forgotten when the device's address claim changes who it is.
9. **Given** a live 129029 received in the last 5 s on the connection, **then** a 129284 with an estimated
   time of arrival has a time to go: the arrival less the fix's time and the time since it was received.
   There is none without such a fix, when the arrival is not available or is past.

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
2. **A name for the destination only when number and place agree** (criterion 8). The database does not
   say that the number of 129284 and the id of 129285 are the same numbering. Alternative: trust the
   number, which could put a wrong name on the mark being steered to. Cost if wrong: a name is missing when
   a plotter's two positions differ by more than 100 m.
8. **The time to go uses the satellites' time on the same connection** (criterion 9), not the computer's
   clock, which nothing on board sets. Alternative: wait for a UTC the engine trusts (#268). Cost if
   wrong: no time to go on a bus without a GNSS that sends 129029.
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
| 8, 9 | `ingest::mapping::course::tests::a_destination_*`, `ingest::mapping::course::tests::a_time_to_go_*`, `ingest::receive::tests::a_gateway_names_the_destination_and_says_the_time_to_go` | unit |

## Out of scope

- Importing the route of 129285: #257.
