# SPEC-0220: Forecast datasets and sampling

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0003, ADR-0014, ADR-0030
- **Issues:** #979 (tracker #988). Builds on SPEC-0219.

## User story

As a skipper or racer, I want to import a forecast and ask what the wind and sea will be at a place and
time, so that I can plan with it offline and know how old it is.

## What this is

A **forecast** handle, which `engine` opens on a data directory without starting a connection, as the
route library is (SPEC-0103). `engine-api` defines what it does.

| Operation | Group (ADR-0003) |
| --- | --- |
| list datasets; sample at a place and time; sample at a list of places and times | read |
| import a file; delete a dataset | change |

A **dataset** is what one run of one model gives for one ensemble member (ADR-0007): centre, model, run
time and member. It is never a file: importing more time steps or quantities of the same run adds to it.
A list entry holds the identity, the quantities, the area, the first and last valid times and the size.

A **sample** gives, for each dataset that covers the place and time, each quantity it has: wind and
gust as speed and the direction they come **from**, pressure, wave height, direction (from) and
period. Each answer has its unit, a quality, the dataset and the age of its run. Nothing is blended
between datasets (#10).

| Quality | Meaning |
| --- | --- |
| exact | on a grid point at a time step |
| interpolated | between points or steps |
| beyond horizon | after the last step or before the first: **no value** |
| missing | the dataset has no value there: **no value** |

The `cli` client gets `forecasts`, `forecast import FILE`, `forecast delete ID` and
`forecast at LAT LON [TIME]` (now, when no time is given), each after the optional `--data-dir`.

## Interpolation

- In space, from the four grid points around the place; in time, linear between the two steps.
- Wind is interpolated as its eastward and northward components (ADR-0007). Wave direction goes round
  the circle: 350° and 10° give 0°, not 180°.
- If the grid point nearest the place is missing, the value is missing. Otherwise missing points among
  the four are left out and the others' weights are scaled up.
- A value over an interval holds for the whole interval and is not interpolated in time.

## Acceptance criteria

Not implemented: #979

1. **Given** an imported dataset, **when** the directory is opened again with no network, **then** it is
   listed and sampled as before.
2. **Given** a grid point and a time step, **then** the sample is the file's value within one part in
   65,534 of its chunk's range.
3. **Given** a place between points or a time between steps, **then** the value follows the rules of
   "Interpolation", and no result lies outside the values it was made from.
4. **Given** a time after the last step or before the first, **then** there is no value and the quality
   is "beyond horizon". The nearest step is never used in its place.
5. **Given** a place that no dataset covers, **then** the answer is empty. **Given** a grid that covers
   every longitude, **then** there is no seam between its last and first columns.
6. **Given** a sample, **then** it names the dataset and the age of its run.
7. **Given** two runs, two models or two members, **then** each is its own dataset and answers for
   itself.
8. **Given** a file that was imported before, **then** nothing is added. **Given** the same quantity and
   step of a dataset with other values, **then** the new ones replace the old, and the report says so.
9. **Given** a file that SPEC-0219 refuses, or a kill during an import, **then** none of that file is in
   the store. A file with no quantity the engine reads is refused.
10. **Given** a deleted dataset, **then** it is no longer listed or sampled, and its space is used again
    or freed.
11. **Given** a database that cannot be read, or of another schema version, **then** every operation
    says so and no value is given.
12. **Given** the reference load of `[timeline]` in `goals/budgets.toml`, **then** the time to sample one
    place at one time, and 10,000 places and times, is measured by a benchmark.

## Budgets

`[timeline]`: this spec records the sampling times; scrubbing is a UI budget (#987).

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 11 | written first, in `envstore`, `database`, `engine` and `cli` | unit and property |
| 12 | `envstore` benchmarks | benchmark |

`envstore` holds the sampling and is pure (ADR-0014); `database` holds the chunks; `engine` puts them
together.

## Out of scope

- Downloads: #980, #981, #982. Requests by email: #983.
- Blending datasets and ranking them: #10. Observations: #11.
- Tides and currents: #985, #986.
- Deleting old runs by itself: datasets stay until deleted. A policy for it is part of #980.
- Use by the router and the route check: #803, #757. A screen: #987.
