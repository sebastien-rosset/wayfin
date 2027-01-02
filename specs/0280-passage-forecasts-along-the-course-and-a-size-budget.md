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
| ICON-EU | 8.6 MB, and 1.5 MB once |

Wind, with cloud cover and precipitation (SPEC-0305) and the fields of SPEC-0355, is counted as 18
fields of GFS (cloud, rain and flags come twice, also as means), 9 of IFS, 8 of HRRR and AROME and 5
of AIFS (a count of fields of the usual size, as many are smaller); waves are three. A chart set (SPEC-0269) is estimated by its kind: 800 MB for
all, 200 MB for Alaska (`AK`, district 17), 100 MB for another district and 70 MB for another state.
Tides, time zones and magnetic models are not estimated.

**Budget.** The download policy (SPEC-0264) holds, for a metered and for an expensive connection, the
most a job may take by itself: 50 MB and 2 MB unless changed, or no limit. It applies to each run.

- A job estimated to be larger waits, and says that the budget holds it. A job added regardless is not
  held.
- A **passage** is not held: its download is made smaller until it fits, first by taking the forecast
  every 6 then every 12 hours, then by reaching less far, never ending with fewer than four forecast times. What
  the crew asked for (wind, waves) is not left out. If it still does not fit, the run says so and is
  tried again.
- A running job that a smaller budget holds stops at its next request. A running passage stops
  when the budget becomes smaller, and is planned again.

A client reads, for a forecast or passage job, the download it would ask for now and its estimated
size. A passage is planned from where the boat is, so it is read from a running engine. `cli` has `job add [...] passage MODEL course KNOTS`, and `budget metered|expensive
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
6. **Given** a running job, **when** the budget becomes smaller than it, **then** it stops at its
   next request; a running passage also stops and is planned again.
7. **Given** a new data directory, **then** the budgets are 50 MB and 2 MB; **given** a changed one,
   **then** it is read back.
8. **Given** a forecast or passage job, **then** a client reads what it would ask for and its estimated
   size.
9. **Given** the `cli` commands, **then** they add a passage along the course and change the budget.

## Budgets

The estimate is arithmetic on the request; listing jobs asks no server.

## Out of scope

- A budget over a day or a month: SPEC-0343.
- Fetching when a new run is published, sources with a limited area for a passage, splitting a request
  over a source's limit: #1203.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine/src/jobs/passage.rs::the_area_holds_every_leg_still_ahead`, `engine/src/jobs/passage.rs::a_leg_is_followed_along_its_path`, `engine/src/jobs/passage.rs::legs_across_180_are_one_area` | unit |
| 1 and 8 | `engine/src/jobs/tests/budget.rs::a_passage_along_the_course_covers_the_points_still_ahead` | integration |
| 2 | `engine/src/jobs/passage.rs::with_nothing_ahead_there_is_nothing_to_get` | unit |
| 2 | `engine/src/jobs/tests/budget.rs::a_passage_along_the_course_needs_one_and_ends_at_its_end` | integration |
| 3 | `engine/src/jobs/size/tests.rs::a_forecast_is_estimated_by_its_source`, `engine/src/jobs/size/tests.rs::a_chart_set_is_estimated_by_its_kind`, `engine/src/jobs/size/tests.rs::a_request_out_of_range_is_estimated_without_overflow` | unit |
| 4 | `engine/src/jobs/tests/budget.rs::a_job_over_the_budget_waits_for_it`, `engine/src/jobs/tests/budget.rs::a_chart_set_has_a_budget_and_a_job_added_regardless_none` | integration |
| 5 | `engine/src/jobs/passage.rs::a_passage_over_the_budget_takes_longer_steps_then_reaches_less_far` | unit |
| 5 | `engine/src/jobs/tests/budget.rs::a_passage_that_cannot_fit_asks_nothing` | integration |
| 6 | `engine/src/jobs/tests/budget.rs::a_running_job_stops_when_the_smaller_budget_holds_it`, `engine/src/jobs/tests/budget.rs::a_running_passage_is_planned_anew_when_the_budget_becomes_smaller` | integration |
| 7 | `engine/src/jobs/tests/budget.rs::the_budgets_are_kept` | integration |
| 8 | `engine/src/jobs/tests/budget.rs::a_client_reads_what_a_job_would_ask_and_its_size` | integration |
| 8 | `engine/tests/api.rs::a_running_engine_says_what_a_passage_would_ask` | integration |
| 9 | `cli/tests/jobs.rs::a_passage_along_the_course_is_added_and_the_budget_changed` | integration |
