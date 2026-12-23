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

## Design

`ingest::mapping::course::says_n2k` reads the typed message and `Mapper::course` names the sender.
`Gateway::receive` gives it as `Received::Course`. The store places an NMEA 2000 sender by its connection,
as it does an NMEA 0183 one; this also places NMEA 2000 AIS sources.

## Budgets

None new.

## Decisions

1. **No name for the destination.** 129284 has a waypoint number only. Alternative: show the number as the
   name, which reads as a name the crew never gave. Cost if wrong: #303.
2. **A terminated navigation voids only the error.** 129284 does not say it, and a plotter that stops
   navigating stops sending it, so its leg ages out in 5 s. Alternative: drop the device's whole course.
3. **Closing speed as sent,** negative when moving away, as the NMEA 0183 WCV.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 3 | `ingest::mapping::course::tests::nmea2000_*` | unit |
| 4 | `ingest::receive::tests::a_gateway_gives_the_course_of_its_device` | unit |
| 5 | `navcore::store::tests::a_device_on_an_addressed_connection_has_its_connections_place` | unit |

## Out of scope

- The destination's name and the time to go: #303.
- Importing the route of 129285: #303, #257.
