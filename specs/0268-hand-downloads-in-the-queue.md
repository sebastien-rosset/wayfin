# SPEC-0268: a download started by hand is a job too

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051
- **Issues:** Part of #1148

## User story

As a skipper, I want a download I started to finish even if the app is closed or the link drops.

## What this is

A forecast download, a time zone file update and a magnetic model update asked for directly (through
`engine-api` or `cli`) are kept as jobs (SPEC-0263) while they run. They run at once on the caller, as
before, and report as before. One that does not get everything, or whose process ends, stays in the
queue and is run again, whatever the download policy says: the crew asked for it.

## Acceptance criteria

1. **Given** a download started by hand, **then** it is listed as running while it runs, and the
   queue's runner does not run it as well.
2. **Given** it got everything, was stopped by its caller, or cannot be run as asked, **then** it is
   no longer listed.
3. **Given** it did not get everything, **then** it waits to be tried again, says why, and runs
   whatever the policy says.
4. **Given** its process ended while it ran, **then** the next runner takes it up.
5. **Given** it is cancelled or paused while it runs, **then** it stops at its next request.
6. **Given** the jobs cannot be stored, **then** the download runs all the same.

## Budgets

Two small writes a download, beside its progress.

A failed update still leaves the time zone and model files as they were (SPEC-0155, SPEC-0174); what
the data directory gains is the job.

## Out of scope

- Tide and current station downloads: SPEC-0271.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 and 2 | `engine/src/jobs/tests.rs::a_hand_download_is_listed_while_it_runs` | integration |
| 3 | `engine/src/jobs/tests.rs::a_hand_download_that_falls_short_stays` | integration |
| 4 | `engine/src/jobs/tests.rs::a_hand_download_left_behind_is_taken_up` | integration |
| 5 | `engine/src/jobs/tests.rs::a_hand_download_stops_when_cancelled` | integration |
| 6 | `engine/src/jobs/tests.rs::a_hand_download_runs_without_a_store` | integration |
