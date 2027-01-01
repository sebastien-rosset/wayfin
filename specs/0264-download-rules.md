# SPEC-0264: connection classes and download rules

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051
- **Issues:** #1152 (tracker #1148)

## User story

As a skipper, I want to say what may be downloaded on which connection and in which situation, so
that downloads start by themselves where they are cheap and never where they cost me.

## What this is

A **download policy** of the data directory holds:

- the **connection** in use: *unmarked*, *free*, *metered* or *expensive*, set by the crew or a client;
- the **categories** allowed on each class: charts, weather, currents and tides, reference data;
- **situations** the crew switches on, each pausing some categories.

A job of the queue (SPEC-0263) waits while the policy holds it, and says what holds it. An unmarked
connection allows nothing. A job added to run **regardless** is not held. A direct download operation
is not a job and is not held.

| Default | Charts | Weather | Currents and tides | Reference |
| --- | --- | --- | --- | --- |
| Free | yes | yes | yes | yes |
| Metered | no | yes | yes | yes |
| Expensive | no | no | no | no |
| Unmarked (the default connection) | no | no | no | no |

One situation exists from the start, off: *ocean race*, pausing charts and reference data.

`engine-api` reads and sets the policy. `cli` has `policy`, `connection CLASS`,
`allow CLASS CATEGORIES`, `situation NAME on|off`, `situation NAME pause CATEGORIES` and
`job add --regardless`. A forecast job is weather.

A job that is added to repeat (SPEC-0263) is what downloads by itself.

## Acceptance criteria

1. **Given** a new data directory, **then** the policy is as the table says.
2. **Given** a policy that is set, **then** it is read back, also after the directory is opened again.
3. **Given** a job whose category the connection does not allow, **then** it is not run, and is listed
   as held by the connection. **Given** a connection that allows it, **then** it runs.
4. **Given** an active situation that pauses a job's category, **then** it is not run, and is listed
   as held by that situation, also where the connection allows it.
5. **Given** a job added regardless, **then** it runs whatever the policy says.
6. **Given** a running job that the policy comes to hold, **then** it stops at its next request and
   waits.
7. **Given** the `cli` commands, **then** they show and change the policy.

## Budgets

The policy is one row, read before a job starts and between its requests.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine/src/jobs/tests.rs::a_new_directory_has_the_usual_policy` | integration |
| 2 | `engine/src/jobs/tests.rs::a_policy_is_kept` | integration |
| 3 | `engine/src/jobs/tests.rs::a_job_waits_for_a_connection_that_allows_it` | integration |
| 4 | `engine/src/jobs/tests.rs::a_situation_holds_what_it_pauses` | integration |
| 5 | `engine/src/jobs/tests.rs::a_job_added_regardless_runs` | integration |
| 6 | `engine/src/jobs/tests.rs::a_running_job_stops_when_it_comes_to_be_held` | integration |
| 7 | `cli/tests/jobs.rs::the_policy_is_shown_and_changed` | integration |

## Out of scope

- A size budget for a metered connection: SPEC-0280.
- Telling networks apart, and a platform's hint of a metered one: #1164. Until then the class stays
  as set when the boat changes network.
- Other kinds of job: #1153, #1154, #1155.
