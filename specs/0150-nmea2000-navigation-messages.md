# SPEC-0150: The NMEA 2000 navigation messages

- **Charter job:** Navigate
- **Issue:** part of #150
- **Builds on:** SPEC-0022 (output guard), SPEC-0143 (active course), SPEC-0149 (writing payloads)

## User story

As the crew, I want my autopilot on NMEA 2000 to steer the leg I am following, under the same rules as the
sentences.

## Design

`ingest::n2k::course` writes the payloads of cross track error (129283) and navigation data (129284) from
plain values. The output guard has one output for each. `submit_message` takes the values, writes the
payload itself and gives back a message that only the guard can make and that cannot be copied, as `submit`
does for a sentence. Nothing sends them yet.

## Acceptance criteria

1. Cross track error is written with mode "autonomous", navigation not terminated, and the error positive
   when the way back is to port (SPEC-0084).
2. Navigation data is written with true bearings, the leg's calculation type, arrival (both the
   perpendicular and the arrival circle, as the sentences say it), the destination and the closing speed;
   what is not known is "not available". ETA and waypoint numbers are not written.
3. A bearing that rounds up to a full turn is written as north.
4. A value the reader would refuse is an error, never a changed number.
5. Both outputs follow the guard's rules as autopilot outputs: off until switched on, only engine values, no
   old inputs, a rate limit and the watchdog.
6. A message passes only for its own output, no sentence passes for a message output, and no bytes of the
   caller reach a message.

## Decisions

1. **Only 129283 and 129284.** Alternative: also 129285 (route and waypoint names), which some displays show,
   at the cost of one more fast packet a second. Recommendation: add it when a device is found that needs it.
   Cost if wrong: an autopilot or display shows no waypoint name, or does not follow.
2. **The sequence identifier is the caller's**, to tie the two messages of one computation together.
   Alternative: the guard counts them, which cannot know which two belong together. Recommendation: the
   caller. Cost if wrong: a device ignores the pairing.
3. **ETA and waypoint numbers are "not available".** Alternative: compute an ETA from the closing speed,
   which jumps with every wave. Recommendation: leave it out. Cost if wrong: a display shows no ETA.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 4 | `n2k::course::tests` | unit |
| 5, 6 | `crates/ingest/tests/output_messages.rs` | unit |

## Changes to existing tests

The watchdog test counts eight autopilot outputs, not six: the two messages are new outputs that share it.

## Out of scope

Joining the bus, writing to a gateway and switching the output on (#150).

## Sources

canboat 9.2.0 and SPEC-0084 for the sign. No NMEA standard was read or copied.
