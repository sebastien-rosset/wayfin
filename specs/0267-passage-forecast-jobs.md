# SPEC-0267: a forecast job for a passage

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051
- **Issues:** #1064 (first part)

## User story

As a navigator on a passage of several days, I want the forecast for the way still ahead fetched
again and again without typing an area or a time span.

## What this is

One more kind of job (SPEC-0263), of the category *weather* (SPEC-0264): a destination, the speed the
boat is expected to make, a source, and wind, waves or both. Each run works out what to download from
where the boat is then. Repeating it (`every`) keeps it current; an hour already kept is not fetched
again (SPEC-0265). Cancelling it stops it.

- The area holds the great circle from the boat to the destination, with a margin of 15 % of the
  distance, at least 2° and at most 10°, rounded out to whole degrees. It may cross 180°.
- It reaches the time to run plus a quarter, hourly steps of 3 h up to 144 h and 6 h beyond (6 h
  always for AIFS), at least four steps and at most the source's last hour.
- Sources: GFS, IFS and AIFS, which are global.
- `cli`: `job add [...] passage gfs|ifs|aifs LATITUDE LONGITUDE KNOTS [--wind] [--waves]`.

## Acceptance criteria

1. **Given** a passage, **then** the area holds the great circle and its margin, in whole degrees,
   also across 180°.
2. **Given** its length and speed, **then** the hours and step are as above.
3. **Given** the boat is within 1 nautical mile of the destination, **then** nothing is downloaded and
   the run has succeeded.
4. **Given** the boat's position is not known or not fresh, **then** nothing is downloaded and the job
   says why and is tried again.
5. **Given** a source that is not global, a speed outside 0.5 to 97 knots, or neither wind nor waves,
   **then** the job is refused.
6. **Given** a passage job, **then** it is kept, listed and held as weather, and `cli` adds and lists
   it.

## Budgets

The requests of one forecast download a run.

## Out of scope

- A size budget (#1163), sources with a limited area, splitting a request, following the active route
  as the destination, Saildocs: #1064 stays open for them.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine/src/jobs/passage.rs::the_area_holds_the_great_circle_and_a_margin` | unit |
| 1 | `engine/src/jobs/passage.rs::the_area_crosses_180` | unit |
| 2 | `engine/src/jobs/passage.rs::the_hours_cover_the_time_to_run_and_a_quarter` | unit |
| 3 and 4 | `engine/src/jobs/tests.rs::a_passage_run_needs_the_position_and_ends_on_arrival` | integration |
| 5 and 6 | `engine/src/jobs/tests.rs::a_passage_job_is_checked_and_kept` | integration |
| 6 | `cli/tests/jobs.rs::a_passage_job_is_added_and_listed` | integration |
