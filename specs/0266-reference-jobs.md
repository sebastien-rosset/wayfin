# SPEC-0266: time zone and magnetic model updates as download jobs

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051
- **Issues:** #1153 (tracker #1148)

## User story

As a skipper, I want the files the app looks things up in to be refreshed by themselves on a cheap
connection.

## What this is

Two more kinds of job (SPEC-0263), of the category *reference data* (SPEC-0264): the time zone file
(SPEC-0155) and a magnetic model (SPEC-0174), standard or high resolution. A job does what the direct
update does. `cli` has `job add timezones` and `job add magnetic [--high]`.

## Acceptance criteria

1. **Given** a job for either file, **then** it is kept and listed as added.
2. **Given** such a job, **then** the policy holds it as reference data.
3. **Given** it is run and the file cannot be fetched or used, **then** it waits and is tried again.
4. **Given** it is run and there is nothing newer than what is held, **then** it has succeeded.
5. **Given** the `cli` commands, **then** they add and list both.
6. **Given** a time zone file saved by a job, or by another process, **then** a running engine uses it
   without being restarted (a magnetic model already is, SPEC-0174).

## Budgets

One request a run, as the direct update.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 and 2 | `engine/src/jobs/tests.rs::a_reference_update_is_a_job_of_reference_data` | integration |
| 3 | `engine/src/jobs/tests.rs::a_reference_file_that_cannot_be_fetched_is_tried_again` | integration |
| 3 and 4 | `engine/src/jobs/tests.rs::nothing_newer_is_a_success_and_anything_else_is_tried_again` | integration |
| 5 | `cli/tests/jobs.rs::reference_updates_are_added_and_listed` | integration |
| 6 | `engine/src/local_time/tests.rs::a_file_another_instance_saved_is_taken_at_the_next_look` | integration |

## Out of scope

- Tide and current stations: #1169.
