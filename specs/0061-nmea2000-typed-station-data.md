# SPEC-0061: NMEA 2000: typed decoders for station reports

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew conditions ahead, I want tide, current, salinity, weather and buoy reports as
values with their time and place, so that a panel can show what a station measured, where and when, and never
presents it as the boat's own reading.

## Coverage goal

Part of #81, twentieth group.

| PGN | Name | Value |
|---|---|---|
| 130320 | Tide Station Data | `TideStation` |
| 130321 | Salinity Station Data | `SalinityStation` |
| 130322 | Current Station Data | `CurrentStation` |
| 130323 | Meteorological Station Data | `MeteorologicalStation` |
| 130324 | Moored Buoy Station Data | `MooredBuoyStation` |

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table for each of the five numbers and keeps
   returning what it did for every other number.
2. Each report carries its mode, UTC date and time, position, station id and (except the buoy, which has none
   in the database) station name.
3. Values are in SI: metres, metres per second, radians, pascals, pascals per second (from Pa/hr), kelvin,
   seconds. Salinity is a ratio (from parts per thousand).
4. A wind direction is given only with a reference the database names. A position needs both angles.
5. **Absent stays absent.** A field that is unknown, out of range or reserved, empty or missing, is `None`.
6. The `n2k_typed` fuzz target covers the five numbers. Tests build payloads from `pgn::definitions`.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Station values are their own types, not mixed with the boat's.** A buoy's wind is not the boat's wind.
   Alternative: reuse the wind and environment types. Trade-off: less code, and a consumer could show a
   station's reading as live on board. Cost if wrong: a refactor.
2. **A current's direction has no north reference.** The database names none. It is given as sent, read as the
   direction the water flows towards (the field's name). Alternative: leave it out. Trade-off: a crew could
   assume true when a device sends magnetic. Recommendation: as sent; decide the reference before anything
   uses it in a plan. Cost if wrong: an error of the local magnetic variation.
3. **No age limit here.** A report carries its own time; deciding when it is stale belongs to whatever stores
   or shows it. Cost if wrong: an old report shown as current, which the consumer's spec must prevent.

## Design

No UI. `ingest::n2k::typed::stations`, re-exported from `ingest::n2k::typed`.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/stations/tests.rs`.

## Changes to existing tests

Two lists of numbers that are not typed named some of these: `typed/power/tests.rs` lists 130060 and 130061
instead of 130320 and 130321, and `typed/environment/tests.rs` lists 130319 instead of 130320. The assertions
are unchanged.

## Out of scope

- Storing or showing the reports, and judging their age.
- The rest of #81.

## Sources

The vendored canboat 9.2.0 database: layouts and lookup tables of the five PGNs (legal question in SPEC-0026
Decision 6). No NMEA standard was read or copied.
