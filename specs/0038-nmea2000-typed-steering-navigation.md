# SPEC-0038: NMEA 2000: typed decoders for steering, navigation data, transmission and log

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (SI inside), ADR-0014, ADR-0026

## User story

As the code that feeds the navigation state, I want the rudder angle, the cross-track error and the data
about the waypoint being steered to that an autopilot, a plotter or a gearbox sends over NMEA 2000 as plain
values in SI, with the log and the gear, so that the steering and the progress along a leg come from the
same typed values as the other PGNs, and a value that is missing or impossible is never shown as a number.

## Coverage goal

Part of #81, fourth group. SPEC-0028, SPEC-0035, SPEC-0036 and SPEC-0037 typed the navigation, environment,
power and time and GNSS PGNs; this spec does the same for six more PGNs of #81:

| PGN | Name | Value |
|---|---|---|
| 127245 | rudder | `Rudder` |
| 127493 | transmission parameters, dynamic | `Transmission` |
| 128275 | distance log (fast packet) | `DistanceLog` |
| 129283 | cross track error | `CrossTrackError` |
| 129284 | navigation data (fast packet) | `NavigationData` |
| 130577 | direction data (fast packet) | `DirectionData` |

The satellites in view (129540), the datum (129044) and the route and waypoint list (129285) follow in later
specs. Nothing here reaches an autopilot or an alarm: these are values read from the bus, not commands.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the six numbers
   (when `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **127245.** `Rudder { instance, direction_order, angle_order, position }`: `direction_order` a
   `RudderDirection` (no order, move to starboard, move to port: the three of `DIRECTION_RUDDER`),
   `angle_order` and `position` signed angles within half a turn either way (as the attitude of SPEC-0028).
3. **127493.** `Transmission { instance, gear, oil_pressure, oil_temperature, status }`: `gear` a `Gear`
   (forward, neutral, reverse: the three of `GEAR_STATUS`), the pressure in pascal and the temperature in
   kelvin, `status` a `TransmissionStatus` of the byte as sent with `bits()`, `contains(flag)` and `flags()`
   for the five named bits of `TRANSMISSION_STATUS_1` (check transmission, over temperature, low oil
   pressure, low oil level, sail drive); the three unnamed bits stay in `bits()` and in no flag (Decision 2).
4. **128275.** `DistanceLog { utc, total, trip }`: the date and the time as `UtcStamp` (SPEC-0037), `total`
   the cumulative distance and `trip` the distance since the last reset, in metres.
5. **129283.** `CrossTrackError { sid, mode, navigation_terminated, xte }`: `mode` a `DataMode` (autonomous,
   differential enhanced, estimated, simulator, manual: the five of `RESIDUAL_MODE`), `navigation_terminated`
   a `bool` (the database's yes and no), `xte` in metres, signed as sent (Decision 1).
6. **129284.** `NavigationData { sid, distance_to_waypoint, bearing_reference, perpendicular_crossed,
   arrival_circle_entered, calculation, eta, bearing_origin_to_destination, bearing_position_to_destination,
   origin_waypoint, destination_waypoint, destination, closing_velocity }`:
   - `distance_to_waypoint` in metres, `closing_velocity` in m/s, signed as sent;
   - `bearing_reference` a `DirectionReference` (true or magnetic); the two bearings are angles in [0, 2π),
     and both are `None` when the reference is "error" (as the heading of SPEC-0028);
   - `perpendicular_crossed` and `arrival_circle_entered` are `bool`s;
   - `calculation` a `BearingMode` (great circle, rhumb line: the two of `BEARING_MODE`);
   - `eta` a `UtcStamp` built from the ETA date and the ETA time;
   - `origin_waypoint` and `destination_waypoint` the numbers as sent;
   - `destination` a `geodesy::Position` when both coordinates are known and in range (as 129025).
7. **130577.** `DirectionData { mode, cog_reference, sid, cog, sog, heading, speed_through_water, set, drift }`:
   `mode` a `DataMode`, `cog_reference` a `DirectionReference`; the angles `cog`, `heading` and `set` in
   [0, 2π); `sog`, `speed_through_water` and `drift` in m/s. A reference of "error" makes `cog` `None` and
   nothing else (the reference is the course's) (Decision 3).
8. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from
   a short payload, is `None`; never zero, never the last value. A code not in a lookup's table is `None`.
   A yes-no that is unknown is `None`, not false.
9. Values are checked against the vendored definitions: each test builds the payload from the database's bit
   layout (`pgn::definitions`), not from a second copy of it.
10. The `n2k_typed` fuzz target covers the six numbers: every number it returns is finite, every angle and
    position is in its range.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The cross-track error is in metres as sent, and which side a positive value is on is not claimed.** The
   database gives the field no description of its sign and no allowed source says which side is positive. Now:
   a signed number that a consumer must not show as "left" or "right". Alternative: guess the convention of
   the NMEA 0183 XTE sentence. Trade-off: a guessed side shows a boat steering to the wrong side of the line
   as correct; an unsigned display loses nothing a crew could trust. Recommendation: as sent, and a
   `deferred` issue (linked below) (#184) for the convention, to settle when a source exists. Cost if wrong: a
   sign flipped in one place.
2. **The transmission status byte is kept as sent, all-ones included.** The database gives the field no
   unknown value; three of its bits name nothing. Alternative: read an all-ones byte as unknown. Trade-off: as
   in SPEC-0036 Decision 2, reading it as unknown could hide five real warnings; keeping it shows a noisy set
   from a sender that means "not available". Recommendation: as sent, the safe direction. Cost if wrong: one
   condition.
3. **A direction reference of "error" removes the course of 130577 and both bearings of 129284, and nothing
   else.** The reference names the direction of the course (130577) or of the bearings (129284); the speeds
   and the heading do not depend on it. Alternative: remove every value of the message. Trade-off: removing
   them throws away speeds the sender did not call wrong. Recommendation: remove only what the reference
   qualifies. Cost if wrong: a filter.
4. **Waypoint numbers are numbers, not identifiers.** The message gives 32-bit numbers; whether they are
   indexes into a route (129285) or an identifier of the plotter is not in the database. Alternative: a
   newtype. Trade-off: a newtype adds a name that implies a meaning nobody has sourced. Recommendation: plain
   numbers. Cost if wrong: a newtype.
5. **Named enums for the lookups.** SPEC-0035 Decision 1 gave the reasons. Cost if wrong: a variant renamed.
6. **Six PGNs in one pull request.** The repository's rule is one spec item per pull request; the six share
   helpers (`UtcStamp`, the lookup and yes-no readers) and are the steering and progress messages an
   autopilot exchanges, as the nine of SPEC-0028 were one family. Cost if wrong: split the pull request.

## Design

No UI. `ingest::n2k::typed::steering`, re-exported from `ingest::n2k::typed`: the structs `Rudder`,
`Transmission`, `TransmissionStatus`, `DistanceLog`, `CrossTrackError`, `NavigationData`, `DirectionData`,
the enums `RudderDirection`, `Gear`, `TransmissionFlag`, `DataMode`, `BearingMode` (each lookup with
`from_code`) and one function per PGN. The helpers of SPEC-0028 and SPEC-0037 (`number`, `code`,
`direction_reference`, `unsigned_angle`, `signed_angle`, `position_in_range`, `UtcStamp`) are shared.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/steering/tests.rs`: for each PGN a payload built with `pgn::definitions` and checked in SI; every
code of the lookups and the codes beyond them; every bit of the transmission status; the unknown, out-of-range
and reserved values of every field; the angle limits; the error reference; short payloads; a loop over every
PGN number for panics. The existing test `a_number_outside_the_table_is_not_typed` names 127493 as an untyped
number; it is changed to name 127494, which stays untyped, because 127493 is now typed (the change SPEC-0036
made for 127489 and SPEC-0037 for 129029).

## Out of scope

- The sign convention of the cross-track error: settled later by SPEC-0084, which replaces Decision 1.
- The satellites in view (129540), the datum (129044), the route and waypoint list (129285) and the other PGNs
  of #81: later specs, listed in #81.
- Names for the other lookups of the database: #161.
- Mapping into the store: #121.

## Sources

The vendored canboat 9.2.0 database: the field layouts of the six PGNs and the lookup tables
`DIRECTION_RUDDER`, `GEAR_STATUS`, `TRANSMISSION_STATUS_1`, `RESIDUAL_MODE`, `DIRECTION_REFERENCE`, `YES_NO`
and `BEARING_MODE` (legal question in SPEC-0026 Decision 6). No NMEA standard was read or copied.
