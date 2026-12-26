# SPEC-0150: The NMEA 2000 navigation messages

- **Charter job:** Navigate
- **Issue:** part of #150
- **Builds on:** SPEC-0022 (output guard), SPEC-0143 (active course), SPEC-0149 (writing payloads)

## User story

As the crew, I want my autopilot on NMEA 2000 to steer the leg I am following, under the same rules as the
sentences.

## Design

`ingest::n2k::course` writes the payloads of cross track error (129283), navigation data (129284) and route
information (129285) from plain values. The output guard has one output for each. `submit_message` takes the
values, writes the payload itself and gives back a message that only the guard can make and that cannot be
copied, as `submit` does for a sentence. Nothing sends them yet.

## Acceptance criteria

1. Cross track error is written with mode "autonomous", navigation not terminated, and the error positive
   when the way back is to port (SPEC-0084).
2. Navigation data is written with true bearings, the leg's calculation type, arrival (both the
   perpendicular and the arrival circle, as the sentences say it), the destination, the closing speed, the
   numbers of the two ends of the leg and the estimated time of arrival; what is not known is "not
   available".
3. A bearing that rounds up to a full turn is written as north.
4. A value the reader would refuse is an error, never a changed number.
5. The three outputs follow the guard's rules: off until switched on, only engine values, no old inputs and a
   rate limit. Cross track error and navigation data share the autopilot watchdog; route information is paced
   as a waypoint.
6. A message passes only for its own output, no sentence passes for a message output, and no bytes of the
   caller reach a message.
7. Route information lists the start and the end of the leg under the numbers that navigation data gives
   them, with the name of the route. A long name is cut so that the message fits a fast packet.

## Decisions

1. **Route information lists only the two ends of the active leg.** Alternative: the whole route, split over
   several messages, so that a display can draw what comes next. Recommendation: the leg first; add the rest
   when a display is found that uses it. Cost if wrong: a display shows no later waypoints.
2. **The ETA is the time to go at the present closing speed**, computed by the caller, and "not available"
   when the boat is not closing. Alternative: smooth it over some minutes, which lags after a change of
   course. Recommendation: the present speed. Cost if wrong: the ETA jumps with the speed.
3. **The sequence identifier is the caller's**, to tie the messages of one computation together. Alternative:
   the guard counts them, which cannot know which belong together. Recommendation: the caller. Cost if wrong:
   a device ignores the pairing.
4. **Route information is sent every 10 seconds, as WPL is.** Alternative: every second, at ten times the bus
   load of this message. Recommendation: 10 seconds. Cost if wrong: a display takes up to 10 seconds to show
   a new waypoint's name.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 4, 7 | `n2k::course::tests` | unit |
| 5, 6 | `crates/ingest/tests/output_messages.rs` | unit |

## Changes to existing tests

The watchdog test counts eight autopilot outputs, not six: the two messages are new outputs that share it. The test of which outputs are not autopilot outputs now names the route
information beside WPL (criterion 5).

## Out of scope

Joining the bus, writing to a gateway and switching the output on (#150).

## Sources

canboat 9.2.0 and SPEC-0084 for the sign. No NMEA standard was read or copied.
