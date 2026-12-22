# SPEC-0028: NMEA 2000: typed decoders for the first nine navigation PGNs

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (SI inside), ADR-0014, ADR-0026

## User story

As the code that feeds the navigation state, I want a position, a course and speed, a heading, a rate of
turn, an attitude, a magnetic variation, a boat speed, a depth and a wind reading from NMEA 2000 as plain
values in SI, with every absent or invalid field absent, so that the data store can take them the way it
takes the same readings from NMEA 0183.

## Coverage goal

Part of #81, first group. SPEC-0027 reads any fixed-layout PGN into named, scaled fields; this spec
turns nine of them into typed values, one function, one struct each:

| PGN | Name | Value |
|---|---|---|
| 129025 | position, rapid update | `PositionRapid` |
| 129026 | COG and SOG, rapid update | `CogSog` |
| 127250 | vessel heading | `Heading` |
| 127251 | rate of turn | `RateOfTurn` |
| 127257 | attitude | `Attitude` |
| 127258 | magnetic variation | `MagneticVariation` |
| 128259 | speed | `Speed` |
| 128267 | water depth | `WaterDepth` |
| 130306 | wind data | `Wind` |

The rest of #81's list follows in further groups (system time and GNSS, engines and batteries, the
environment PGNs, route and waypoint PGNs), one spec each. The time of a message is `Message.time`
(SPEC-0024) and is not part of these values.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload) -> Option<Typed>` returns `None` for a number outside the table above
   and when `pgn::decode` gives nothing; otherwise the variant of the PGN. It never panics.
2. **129025.** `PositionRapid { position: Option<Position> }`: both fields known and in range (latitude
   within ±90 degrees, longitude within ±180), else `None`. A position half known is not a position.
3. **129026.** `CogSog { reference, course, speed }`: `course` is an `Angle` in [0, 2π), `speed` in m/s, `reference` the
   `DirectionReference` (`True` or `Magnetic`).
4. **127250.** `Heading { heading, deviation, variation, reference }`: angles in radians; `heading` in [0, 2π);
   `deviation` and `variation` within [-π, π].
5. **127251.** `RateOfTurn { rate }`: rad/s, positive to starboard.
6. **127257.** `Attitude { yaw, pitch, roll }`, each within [-π, π].
7. **127258.** `MagneticVariation { source, variation }`: `source` is the database's code (0 manual, 1
   automatic chart, 2 automatic table, 3 automatic calculation, 4 and above the world magnetic model
   releases); `variation` within [-π, π].
8. **128259.** `Speed { through_water, over_ground, water_speed_type }`: m/s;
   `water_speed_type` is `WaterSpeedType` (paddle wheel, pitot tube, Doppler, correlation, electromagnetic).
9. **128267.** `WaterDepth { depth, offset, range }`: metres; `depth` below the transducer, `offset` as sent
   (positive to the waterline, negative to the keel), `range` the greatest depth the transducer measures.
10. **130306.** `Wind { speed, angle, reference }`: speed in m/s, `angle` in [0, 2π) and `reference` a
    `WindReference` (`TrueNorth`, `MagneticNorth`, `Apparent`, `TrueBoat`, `TrueWater`).
11. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing
    from a short payload, is `None`; never zero, never the last value.
12. **Out-of-range angles are absent, not wrapped.** A course, heading or wind angle outside [0, 2π), and a signed
    angle outside [-π, π], is `None` (Decision 2).
13. **A reference of `Error`** (code 2 of the direction reference) makes the angles of that message absent
    (Decision 3). An unknown reference code gives `None` for the reference and, for the angle of a wind, `None`
    (Decision 4).
14. Values are checked against the vendored definitions: each test builds the payload from the database's bit
    layout (`pgn::definitions`), not from a second copy of it.
15. A fuzz target `n2k_typed` calls `typed` on arbitrary PGNs and payloads; every float it returns is finite
    and in the ranges above.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One struct per PGN, not one common measurement type.** The structs mirror the NMEA 0183 ones
   (`Angle`, `Position`, metres, m/s). Alternative: map straight to the store's keys. Trade-off: that
   needs the sentence-to-store mapping (#121), which is a design of its own and would block this; one
   struct per PGN is small and the mapping can be written once for both protocols. Recommendation: structs.
   Cost if wrong: a mapping layer rewritten.
2. **An angle outside its range is absent.** Alternative: wrap into [0, 2π). Trade-off: a 16-bit heading
   at 0.0001 rad reaches 6.5531 (above 2π = 6.2832); wrapping would hide a sender error as a plausible
   heading; absent shows that the value is not usable. ADR-0013's "no silent change" and the charter's "no stale
   value shown as live" point the same way. Recommendation: absent. Cost if wrong: one `rem_euclid`.
3. **The reference `Error` removes the angles.** Direction reference code 2 is "error" in the database: the
   sender says the value is not valid. Alternative: pass the angle with the reference `Error`. Trade-off:
   a consumer that ignores the reference would show an angle the sender called invalid. Recommendation: absent.
   Cost if wrong: a variant on the enum.
4. **A wind angle without a known reference is absent; the speed is kept.** An angle with no reference could be
   apparent or true, and the difference is a 10 to 20 degree error under way. Recommendation: absent.
   Cost if wrong: loosen one condition.
5. **Lookups become small enums only where the meaning is needed now.** `DirectionReference`, `WindReference`
   and `WaterSpeedType` have names from the database's lookup tables; the variation `source` stays a code
   (nothing decides on it) until #161 gives names. A code not in the table is `None`.
6. **Nine PGNs, the list from #81's first rows, in one pull request.** Alternative: one PGN per pull request
   (the repository's rule is one spec item per pull request). Trade-off: nine reviews of the same shape against one
   review of nine functions sharing a helper (`f64` with range check). Recommendation: one, because they share the
   helpers and the table above is the item. Cost if wrong: split the pull request.

## Design

No UI. `ingest::n2k::typed`: `typed`, `Typed`, the nine structs and the three enums. Helpers (not public): read a
named `Number` from a `Decoded`, check a range, build an `Angle`.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/tests.rs`: for each PGN, a payload built with `pgn::definitions` and checked in SI; unknown, out of range, reserved and short
payloads; range edges (just inside, just outside) for each range check; references and the three enums
(every code); a loop over every PGN number and odd payloads for panics.

## Out of scope

- The other PGNs of #81: further groups, one spec each (tracked on #81).
- Names for the other lookups: #161.
- Mapping into the store, with the time and the source: #121.

## Sources

The vendored canboat 9.2.0 database: the field layouts of the nine PGNs and the lookup tables
`DIRECTION_REFERENCE`, `WIND_REFERENCE`, `WATER_REFERENCE` and `MAGNETIC_VARIATION` (legal question in
SPEC-0026 Decision 6). No NMEA standard was read or copied.
