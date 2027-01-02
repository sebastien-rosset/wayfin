# SPEC-0344: A daily job keeps its local time

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051
- **Issues:** #1260. Builds on SPEC-0263 and SPEC-0293.

## User story

As a skipper, I want the forecast I set for 06:00 to be downloaded at 06:00 every day, also after the
clocks change.

## What this is

A job whose start is given as a local time (SPEC-0293) and that repeats every whole number of days keeps
that time of day and that zone. After a run, its next start is when a clock of the zone next shows the
time, that many days on. The zone is resolved at each run, so `display` follows the boat.

A job whose start is an instant, or that repeats every other span, repeats after that span as before.

## Acceptance criteria

1. **Given** a daily job set for a local time, **when** a run succeeds, **then** its next start is the next
   day at that time on the zone's clock, also across a clock change.
2. **Given** a time that a clock change skips, **then** that day it starts at the instant the clock moves
   to; **given** one it repeats, **then** once, the first time.
3. **Given** a start that is an instant, or a span that is not whole days, **then** it repeats after the
   span.
4. **Given** such a job, **then** a client reads the time and zone it keeps, also after the store is
   opened again.
5. **Given** `job add --at TIME`, **then** the job starts then, `TIME` written as SPEC-0293 says.

## Decisions

- Repeating after days counts from the run that succeeded. A run within 6 hours before the time counts
  for that time, so that a job that ran late at night is not run again the same morning.

## Out of scope

- Days of the week.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 4 | `engine::jobs::tests::repeat::a_daily_job_keeps_its_local_time_across_a_clock_change` | unit |
| 2 | `engine::jobs::tests::repeat::a_skipped_time_and_a_repeated_one_are_taken_once` | unit |
| 3 | `engine::jobs::tests::repeat::other_repeats_are_after_the_span` | unit |
| 5 | `cli/tests/jobs.rs::a_job_is_added_with_a_start_and_keeps_its_local_time` | integration |
