# SPEC-0041: NMEA 2000: typed decoder for heading and track control

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (SI inside), ADR-0014, ADR-0026

## User story

As the code that feeds the navigation state, I want what an autopilot says it is steering (the mode, the
heading or track it follows, the limits it works within, the rudder it orders and the warnings it raises) as
plain values in SI, so that the crew's screen can show "pilot steering 215°, off-heading limit exceeded" from
the same typed values as the other PGNs, and a value that is missing or impossible is never shown as a number.

## Coverage goal

Part of #81, eighth group: PGN 127237, heading and track control (a fast packet of 21 bytes). The configuration
information (126998) and the route and waypoint list (129285) are not here: they carry strings of variable
length, which `pgn::decode` cannot read yet (#160). Nothing here reaches an autopilot or an alarm: the values
are what the sender says it is doing, read from the bus. They are orders and settings, not measurements, and a
consumer must not show them as the boat's heading or rudder.

## Acceptance criteria

1. `n2k::typed::typed(127237, payload)` returns `Typed::HeadingTrackControl(HeadingTrackControl)` when
   `pgn::decode` gives a message, and keeps returning what it did for the neighbours 127236 and 127238.
2. `HeadingTrackControl` has: `rudder_limit_exceeded`, `off_heading_limit_exceeded`,
   `off_track_limit_exceeded` and `override_active`, each a `bool` (the database's yes and no);
   `steering_mode` a `SteeringMode` (main steering, non-follow-up device, follow-up device, heading control
   standalone, heading control, track control: the six of `STEERING_MODE`); `turn_mode` a `TurnMode` (rudder
   limit controlled, turn rate controlled, radius controlled: the three of `TURN_MODE`); `heading_reference`
   a `DirectionReference` (true or magnetic); `commanded_rudder_direction` a `RudderDirection` (SPEC-0038);
   `commanded_rudder_angle` a signed angle within half a turn either way; `heading_to_steer`, `track` and
   `vessel_heading` angles in [0, 2π); `rudder_limit` and `off_heading_limit` angles within half a turn
   (Decision 3); `radius_of_turn_order` and `off_track_limit` in metres, signed as sent;
   `rate_of_turn_order` in rad/s, signed as sent.
3. A heading reference of "error" makes `heading_to_steer`, `track` and `vessel_heading` `None` and nothing
   else (Decision 2).
4. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from
   a short payload, is `None`; never zero, never the last value. A code not in a lookup's table is `None`. A
   yes-no that is unknown is `None`, not false.
5. Values are checked against the vendored definitions: each test builds the payload from the database's bit
   layout (`pgn::definitions`), not from a second copy of it.
6. The `n2k_typed` fuzz target covers 127237: every number it returns is finite, every angle is in its range.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Named enums for the two lookups, `SteeringMode` and `TurnMode`.** SPEC-0035 Decision 1 gave the reasons:
   the tables are small and the names are the database's. Alternative: numbers as sent. Trade-off: a number
   needs a table at every use. Cost if wrong: a variant renamed.
2. **A heading reference of "error" removes the three directions it qualifies and nothing else.** The
   reference is the one of the heading to steer, the track and the vessel heading; the limits, the rudder and
   the warnings do not depend on it. Same as SPEC-0038 Decision 3. Alternative: remove every value. Trade-off:
   that throws away an off-track warning the sender did not call wrong. Cost if wrong: a filter.
3. **The rudder limit and the off-heading limit are within half a turn.** They are widths, and a width above
   half a turn is no limit a helm can have. The database gives both an unsigned 16-bit field that reaches
   6.5 rad. Alternative: [0, 2π) as for a heading. Trade-off: the wider range shows a sender fault as a limit.
   Cost if wrong: one constant.
4. **The radius, the rate of turn and the off-track limit have no range check.** The database gives them
   signed 16-bit fields and no source says where to cut. Cost if wrong: a limit added later.
5. **One PGN in one pull request.** The group is small because 126998 and 129285 wait for #160.

## Design

No UI. `ingest::n2k::typed::control`, re-exported from `ingest::n2k::typed`: the struct `HeadingTrackControl`,
the enums `SteeringMode` and `TurnMode` (each with `from_code`) and one function. The helpers of SPEC-0028 and
SPEC-0038 (`number`, `code`, `direction_reference`, `unsigned_angle`, `signed_angle`, the yes-no reader,
`RudderDirection`) are shared.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/control/tests.rs`: a payload built with `pgn::definitions` and checked in SI; every code of the two
lookups and codes beyond them; the unknown, out-of-range and reserved values of every field; the angle limits;
the error reference; short payloads; a loop over every length for panics. The existing test
`a_number_outside_the_table_is_not_typed` names a neighbour of the table; the neighbours checked here (127236
and 127238) are not typed, so it does not change.

## Out of scope

- The configuration information (126998) and the route and waypoint list (129285): #160 first.
- Names for the other lookups of the database: #161.
- Mapping into the store: #121.
- Sending any heading or track order: nothing here writes to the bus.

## Sources

The vendored canboat 9.2.0 database: the field layout of 127237 and the lookup tables `STEERING_MODE`,
`TURN_MODE`, `DIRECTION_RUDDER`, `DIRECTION_REFERENCE` and `YES_NO` (legal question in SPEC-0026 Decision 6).
No NMEA standard was read or copied.
