# SPEC-0255: tide heights and streams from harmonic constants

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0014
- **Issues:** #985 (tracker #988).

## User story

As a skipper or racer, I want the height of the tide and the set of the stream at any time, with no
connection, so that I can plan a passage and time a tide gate offline.

## What this is

The prediction itself, in `envstore`: from a station's mean level or mean flow and its harmonic
constituents (amplitude and Greenwich phase), the height or the signed speed along the flood axis at
any instant, as a continuous function of time (ADR-0007). Where station data comes from and how
`engine-api` gives it is a spec of its own.

The constituents are NOAA's 37, by NOAA's names, with the astronomical arguments and nodal
corrections of Schureman, *Manual of harmonic analysis and prediction of tides* (1958), evaluated at
the instant asked for. (NOAA holds the nodal corrections for a year, which is most of the difference
from its predictions.) A constituent of another name is refused.

## Acceptance criteria

1. **Given** each of the 37 constituents, **then** its speed is NOAA's.
2. **Given** the constants NOAA publishes for a tide station, **then** the heights agree with NOAA's
   own predictions within 3 cm, in years across the 18.6-year nodal cycle.
3. **Given** the constants of a current station, **then** the speed along the flood axis agrees with
   NOAA's prediction within 0.05 m/s.
4. **Given** a constituent that is not known or is there already, a mean or an amplitude that is not
   a number within 100 m or 100 m/s of nothing, or a phase that is not finite, **then** it is refused
   and the rest is as before. Any time gives a finite value.

## Tests

NOAA's constants and predictions for five stations, in `crates/envstore/tests/data/tides`, three days in
each of 2016, 2025, 2026 and 2034. The furthest off are 2.5 cm and 0.012 m/s.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `envstore/tests/tides.rs::each_constituent_has_noaas_speed` | integration |
| 2 | `envstore/tests/tides.rs::heights_agree_with_noaas_predictions` | integration |
| 3 | `envstore/tests/tides.rs::streams_agree_with_noaas_predictions` | integration |
| 4 | `envstore/tests/tides.rs::what_is_not_known_is_refused` | integration |

## Out of scope

- Station data: import, storage, `engine-api` and `cli`: the next spec of #985.
- High and low water, slack water and maximum stream as events: SPEC-0300. Subordinate stations
  (given only as offsets from another station): #1271.
- A screen: #987.
