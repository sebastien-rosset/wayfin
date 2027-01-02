# SPEC-0343: A download allowance over a day and a month

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051
- **Issues:** #1202. Builds on SPEC-0264 and SPEC-0280.

## User story

As a skipper who pays for what arrives, I want to say how much may be downloaded in a day and in a month,
so that a job that repeats cannot use up my plan.

## What this is

The download policy holds, for a metered and for an expensive connection, an **allowance** for a day and one
for a month, none unless set. The engine counts the bytes its downloads receive on such a connection, for
each day of UTC; a month is the calendar month. It counts what jobs and downloads asked for by hand
receive, not mail and not what the protocols add.

## Acceptance criteria

1. **Given** a metered or expensive connection, **then** the bytes received are counted to its class, and a
   client reads them for today and this month, also after the store is opened again; on a free connection
   nothing is counted.
2. **Given** an allowance used up, **then** a job waits and is listed as held by the day's or the month's
   allowance; the next day, or month, it runs.
3. **Given** a job estimated larger than what is left, **then** it waits; a passage is made to fit what is
   left (SPEC-0280), and one that cannot fit says so and is tried again, as under a budget.
4. **Given** a running job, **when** the allowance is used up, **then** it stops at its next request.
5. **Given** a job added regardless, **then** it runs, and what it receives is counted.
6. **Given** a new data directory, **then** there is no allowance; a set one is read back.
7. **Given** the `cli` command `allowance`, **then** it sets one, and the policy lists it with what was used.

## Decisions

- Days and months of UTC, not of the boat's zone: a crossing would otherwise make a day of 23 or 25 hours.

## Out of scope

- A billing period that starts on another day of the month, and counting mail.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine::download::tests::what_is_received_is_counted`, `engine::jobs::tests::allowance::what_a_job_receives_is_counted_by_its_connection` | unit |
| 2, 6 | `engine::jobs::tests::allowance::a_job_waits_once_the_allowance_is_used_up` | unit |
| 3 | `engine::jobs::tests::allowance::a_job_larger_than_what_is_left_waits_and_a_passage_fits_it` | unit |
| 4 | `engine::jobs::tests::allowance::a_running_job_stops_when_the_allowance_is_used_up` | unit |
| 5 | `engine::jobs::tests::allowance::a_job_added_regardless_runs_and_is_counted` | unit |
| 7 | `cli/tests/jobs.rs::an_allowance_is_set_and_listed` | integration |
