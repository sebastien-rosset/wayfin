# SPEC-0263: a stored queue of download jobs

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051
- **Issues:** #1151 (tracker #1148)

## User story

As a skipper on a poor connection, I want to say what to download and when, and have it happen, so
that I do not have to watch a download or ask again when it fails.

## What this is

A **job** is a request to download, kept in the data directory until it is cancelled. The first kind is
a forecast download (SPEC-0221). A job has a priority, and optionally the time before which it does not
start and how often it repeats (at least every 15 minutes). It is **waiting**, **running**, **paused**,
**done** or **failed**, says how far it is, and keeps the last problem.

`engine-api` lists the jobs, adds, replaces, pauses, resumes and cancels them, and runs those that are due. A
running engine runs them by itself. Progress is followed by listing. `cli` has `jobs`, `job add
forecast ...`, `job pause|resume|cancel ID` and `job run`.

## Acceptance criteria

1. **Given** a job added, **then** it is listed as waiting with its request, also after the data
   directory is opened again.
2. **Given** due jobs, **when** they are run, **then** the higher priority starts first, the older
   among equals, at most three at once, and each that succeeds is done.
3. **Given** a job whose start time has not come, **then** it is not run. **Given** a repeating job
   that succeeded, **then** it is waiting until its interval after that.
4. **Given** a job that is paused, **then** it is not run; one that is running stops at its next
   request and stays paused. **Given** it is resumed, **then** it is due at once, also when it was done
   or failed.
5. **Given** a job that is cancelled, **then** it is no longer listed and one that is running stops at
   its next request.
6. **Given** a download that did not get everything, **then** the job waits 1, 5, 15 and from then on
   60 minutes before it is tried again, and says why. **Given** a request that is out of range,
   **then** the job has failed.
7. **Given** a process running the jobs of a data directory, **then** another does not run them.
8. **Given** a job left running by a process that ended, **then** the next to run the jobs takes it up.
9. **Given** the runner is told to stop, **then** the running jobs stop at their next request and wait.
10. **Given** a running engine, **then** a due job is run without being asked again.
11. **Given** the `cli` commands, **then** they add, list, pause, resume and cancel jobs.
12. **Given** a newer request in the place of a job, **then** the old one is gone and the new one
    listed, in one change, and the old one stops at its next request if it runs.

## Budgets

A download run as a job makes the same requests as the same download asked for directly. An engine
with no job file looks for one once a second.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine/src/jobs/tests.rs::a_job_is_kept_with_its_request` | integration |
| 2 | `engine/src/jobs/tests.rs::due_jobs_start_by_priority_then_age` | integration |
| 3 | `engine/src/jobs/tests.rs::a_job_waits_for_its_time_and_repeats` | integration |
| 4 | `engine/src/jobs/tests.rs::a_paused_job_is_not_run_until_resumed` | integration |
| 5 | `engine/src/jobs/tests.rs::a_cancelled_job_is_gone_and_stops` | integration |
| 6 | `engine/src/jobs/tests.rs::a_download_that_falls_short_is_tried_later_and_later` | integration |
| 7 and 9 | `engine/src/jobs/tests.rs::one_runner_has_a_directory_and_stops_when_told` | integration |
| 8 | `engine/src/jobs/tests.rs::a_job_left_running_is_taken_up` | integration |
| 10 | `engine/src/jobs/tests.rs::a_running_engine_runs_a_due_job` | integration |
| 11 | `cli/tests/jobs.rs::jobs_are_added_listed_paused_resumed_and_cancelled` | integration |
| 12 | `engine/src/jobs/tests.rs::a_job_is_replaced_by_a_newer_one`, `cli/tests/jobs.rs::jobs_are_added_listed_paused_resumed_and_cancelled` | integration |

## Out of scope

- Fetching only what a repeat lacks: #1135.
- Connection classes, rules and estimated sizes: #1152.
- Other kinds of job: #1153, #1154, #1155.
