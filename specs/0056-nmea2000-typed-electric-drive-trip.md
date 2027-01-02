# SPEC-0056: NMEA 2000: typed decoders for electric drives, energy storage and trip parameters

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew how much range is left, I want the electric drive, energy storage and trip fuel
messages as values in SI units, so that a panel can show charge, time and distance to empty and fuel used, and
shows "not known" where the boat did not say.

## Coverage goal

Part of #81, eighteenth group.

| PGN | Name | Value |
|---|---|---|
| 127490 | Electric Drive Status, Dynamic | `ElectricDriveStatus` |
| 127491 | Electric Energy Storage Status, Dynamic | `EnergyStorageStatus` |
| 127494 | Electric Drive Information | `ElectricDriveInformation` |
| 127495 | Electric Energy Storage Information | `EnergyStorageInformation` |
| 127496 | Trip Parameters, Vessel | `VesselTripParameters` |
| 127497 | Trip Parameters, Engine | `EngineTripParameters` |

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table for each of the six numbers (when
   `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. Every value with a unit in the database is in SI: kelvin, seconds, metres, amperes, volts, watts, joules
   (from kWh), cubic metres (from litres), cubic metres per second (from L/h), radians per second (from rpm).
3. The state of charge is a ratio from 0 to 1; a value above full is `None`.
4. A field the database gives no unit and no named values is the number as sent (Decision 1).
5. **Absent stays absent.** A field that is unknown, out of range or reserved, or missing from a short payload,
   is `None`; never zero.
6. The `n2k_typed` fuzz target covers the six numbers. Tests build payloads from `pgn::definitions`.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Fields with no unit and no value names stay numbers as sent:** drive modes, motor type, cooling and
   heating status and shaft torque. Several look like percent or N·m. The database (10.2.0) now names the
   storage mode, chemistry and full and empty status, which are given as their numbers, and gives the
   state of health and the charge limits in percent, which are ratios. Alternative: assume those units. Trade-off: a plausible unit that is wrong on some device
   shows the crew a wrong value. Recommendation: as sent until a manual or a capture names the unit. Cost if
   wrong: a type change in the API.
2. **The three fuel rates of 127497 keep the database's unit, L/h, as cubic metres per second**, including
   "economy" fields, whose names suggest fuel per distance. Alternative: leave the economy fields undecoded.
   Recommendation: follow the database and check against a captured log when one is available. Cost if wrong:
   a unit fix in `tools/gen_pgn_tables.py` or here.
3. **127490, 127491, 127494 and 127495 are marked incomplete in the database** (field lengths and resolutions
   are unconfirmed) and are typed anyway (SPEC-0050 Decision 1). Nothing consumes them yet. Alternative: wait
   for a real device's log. Cost if wrong: values off by a factor until the layout is corrected.

## Design

No UI. `ingest::n2k::typed::drive` and `::trip`, re-exported from `ingest::n2k::typed`.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/drive/tests.rs` and `trip/tests.rs`: every field in SI units, every special value, short payloads,
a loop for panics.

## Changes to existing tests

Three lists of numbers that are not typed named some of these six. `typed/tests.rs` uses 128776 instead of
127494; `typed/steering/tests.rs` the same; `typed/power/tests.rs` lists 127487 and 128776 to 128778 instead of
127487, 127490 and 127494 to 127497. The assertions are unchanged.

## Out of scope

- Storing or showing the values.
- The rest of #81.

## Sources

The vendored canboat database (10.2.0, which lays 127491 and 127495 out differently from 9.2.0: currents
unsigned, no motor type in 127495): the field layouts and units of the six PGNs (legal question in SPEC-0026
Decision 6). No NMEA standard was read or copied.
