# SPEC-0280: passage forecasts along the active course, and a size budget

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051
- **Issues:** #1064, #1163

## User story

As a navigator on passage, I want the forecast to cover the route I am actually following, and as a
skipper I want to say how much a download may take on a connection I pay for.

## What this is

**The active course.** A passage job (SPEC-0267) is bound either for a position or for the active
course (SPEC-0143). For the course, each run covers the way from the boat through every point still
ahead, each leg along its own path (rhumb line or great circle), and reaches the time to run over
that distance.

**Estimated size.** A forecast download has a size estimated before it is asked for:

| Source | Estimate, for each forecast time |
| --- | --- |
| GFS | for each field, 200 bytes and 1.2 bytes for each point of the area at 0.25° |
| HRRR | for each field, 200 bytes and 1.8 bytes for each point of the area at 0.03° |
| IFS, AIFS | 650 kB for each field, whatever the area |
| AROME | 600 kB for each field, whatever the area |
| ICON-EU | 4 MB, and 1.5 MB once |

Wind is four fields and waves three. A chart set (SPEC-0269) is estimated by its kind: 800 MB for
all, 200 MB for Alaska (`AK`, district 17), 100 MB for another district and 70 MB for another state.
Tides, time zones and magnetic models are not estimated.

**Budget.** The download policy (SPEC-0264) holds, for a metered and for an expensive connection, the
most a job may take by itself: 50 MB and 2 MB unless changed, or no limit. It applies to each run.

- A job estimated to be larger waits, and says that the budget holds it. A job added regardless is not
  held.
- A **passage** is not held: its download is made smaller until it fits, first by taking the forecast
  every 6 then every 12 hours, then by reaching less far, never less than four forecast times. What
  the crew asked for (wind, waves) is not left out. If it still does not fit, the run says so and is
  tried again.
- A running job stops at its next request when the budget becomes smaller.

A client reads, for a forecast or passage job, the download it would ask for now and its estimated
size. `cli` has `job add [...] passage MODEL course KNOTS`, and `budget metered|expensive
MEGABYTES|none`.

## Acceptance criteria

1. **Given** a passage bound for the active course, **then** its area holds every leg still ahead,
   along its path, with the margin of the whole distance, and its hours follow that distance.
2. **Given** no active course, **then** nothing is downloaded, the job says why and is tried again.
   **Given** that the boat has arrived at the last point, **then** the run has succeeded.
3. **Given** a forecast request, **then** its estimated size is as the table says.
4. **Given** a forecast or chart set job larger than the budget of the connection, **then** it is not
   run and is listed as held by the budget. **Given** a larger budget, no budget or a job added
   regardless, **then** it runs.
5. **Given** a passage larger than the budget, **then** it is downloaded with a longer step, then with
   fewer hours, so that it fits; **given** it cannot fit, **then** nothing is asked and the job says so.
6. **Given** a running job, **when** the budget becomes smaller, **then** it stops at its next request.
7. **Given** a new data directory, **then** the budgets are 50 MB and 2 MB; **given** a changed one,
   **then** it is read back.
8. **Given** a forecast or passage job, **then** a client reads what it would ask for and its estimated
   size.
9. **Given** the `cli` commands, **then** they add a passage along the course and change the budget.

## Budgets

The estimate is arithmetic on the request; listing jobs asks no server.

## Out of scope

- A budget over a day or a month, counted from what was received: #1202.
- Fetching when a new run is published, sources with a limited area for a passage, splitting a request
  over a source's limit: #1203.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
