# SPEC-0048: NMEA 2000: typed decoders for leeway, heave, set and drift, and vessel speed components

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew how the boat is really moving (sideways through the water, with the current and
over the waves), I want the motion values that instruments put on the NMEA 2000 bus as plain values with units and
signs fixed, so that a leeway, a set and drift or a speed component that the sender does not have is never shown
as zero, and a value the sender marks as in error is never shown as a measurement.

## Coverage goal

Part of #81, twelfth group. This spec stacks on SPEC-0047.

| PGN | Name | Value |
|---|---|---|
| 128000 | Leeway angle | `Leeway` |
| 127252 | Heave | `Heave` |
| 129291 | Set and drift, rapid update | `SetAndDrift` |
| 130578 | Vessel speed components (fast packet) | `VesselSpeedComponents` |

PGN 128001 (vessel acceleration) is not covered and not planned: no source we may use gives the unit or the
resolution of its fields (Decision 4). Nothing here is a
command: these are values read from the bus, and nothing reaches an autopilot.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the four numbers (when
   `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **128000.** `Leeway { sid, leeway }`: `sid` as sent; `leeway` an `Angle` within half a turn either way
   (positive as the database defines it, not interpreted: Decision 1), `None` when unknown, out of range or beyond
   half a turn.
3. **127252.** `Heave { sid, heave, delay, delay_source }`: `heave` metres, signed as sent; `delay` seconds, not
   negative; `delay_source` a `DelaySource` for the four codes of the database (0 user defined, 1 minimum
   defined, 2 factory default, 3 maximum supported), `None` for any other.
4. **129291.** `SetAndDrift { sid, reference, set, drift }`: `reference` a `DirectionReference` (true or
   magnetic); `set` an `Angle` from 0 up to a full turn; `drift` m/s, not negative. When the sender's reference
   is "error" (2), `reference` and `set` are `None` and `drift` is kept, as for 129026 (SPEC-0028 Decision 3).
5. **130578.** `VesselSpeedComponents { water_longitudinal, water_transverse, ground_longitudinal, ground_transverse,
   stern_water, stern_ground }`, each `Option<f64>` in m/s, signed as sent.
6. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from a
   short payload, is `None`; never zero.
7. Values are checked against the vendored definitions: each test builds the payload from the database's bit layout
   (`pgn::definitions`).
8. The `n2k_typed` fuzz target covers the four numbers: every angle is within its range and every number is finite.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The signs of the leeway, the heave and the speed components are the database's and are not interpreted.** What
   a positive leeway means (the boat sliding to port or to starboard) is not in the vendored database in a form this
   project may rely on (ADR-0026), as for the cross-track error (#184). Alternative: assume the usual convention.
   Trade-off: a wrong assumption shows the boat sliding the wrong way, which is worse than a number with a documented
   "sign not interpreted". Recommendation: as sent; a head that shows the sign needs a captured log first. Cost if
   wrong: a documented convention later and a sign flip in one place.
2. **An "error" reference of the set and drift hides the set but not the drift.** Same rule as 129026. Alternative:
   hide both. Trade-off: a drift without a direction is still a speed of the water. Cost if wrong: one field.
3. **The heave's delay source is an enum of the four codes of the database.** Alternative: the raw number. Cost if
   wrong: a conversion.
4. **Vessel acceleration (128001) is not typed, and no work is planned for it.** Its three fields are whole
   numbers in an unknown unit at an unknown scale. Checked on 2026-12-24: the vendored canboat 9.2.0 database and
   canboat 10.1.0 give none and mark the definition incomplete, the n2k-signalk converter and the
   ttlappalainen/NMEA2000 library do not handle the PGN, and the manuals looked at (Furuno SC-33 and SCX-20
   setting tool, Hemisphere technical reference, Garmin) do not list it. One library, fliuzzi02/nmealib (MIT),
   gives m/s² at 0.01 and names no source for it. Alternative: take its figure into the supplement
   (SPEC-0057). Trade-off: if it is a guess, the value looks plausible and is off by a factor. The PGN stays in the catalogue and decodes to its raw numbers. Reopen with a manufacturer's
   manual, or a captured log from a device whose motion is known: the unit and resolution then go in the
   supplement (SPEC-0057) and `Acceleration` gets a spec. Cost if wrong: one more PGN later.
5. **Four PGNs in one pull request**, all of them motion values with no shared state. Cost if wrong: split the
   pull request.

## Design

No UI. `ingest::n2k::typed::motion`, re-exported from `ingest::n2k::typed`: `Leeway`, `Heave`, `DelaySource`,
`SetAndDrift`, `VesselSpeedComponents` and one function per PGN.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/motion/tests.rs`: a payload built with `pgn::definitions` for each PGN; every code of the lookups and
the codes beyond them; every field's unknown, out-of-range and reserved values; angles at their limits; signs;
short payloads; a loop over the four numbers for panics.

## Changes to existing tests

`each_pgn_gives_its_own_variant` of SPEC-0038 (`typed/steering/tests.rs`) lists neighbours that are not typed, and
130578 is typed now; the list takes 130579 (system configuration, still untyped) in its place. The same assertion
holds over numbers that remain untyped (a neighbour list that became wrong).

## Out of scope

- Vessel acceleration (128001): not planned (Decision 4).
- A head's use of these values, and the meaning of their signs: a captured log first (#184 is the same question).

## Sources

The vendored canboat 9.2.0 database: the field layouts of 128000, 127252, 129291 and 130578 and the lookup tables
`DELAY_SOURCE` and `DIRECTION_REFERENCE` (legal question in SPEC-0026 Decision 6). No NMEA standard was read or
copied.
