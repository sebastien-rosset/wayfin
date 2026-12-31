# SPEC-0271: tide downloads are jobs

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051
- **Issues:** #1169

## User story

As a skipper, I want tides and currents downloaded like everything else: when my rules allow it,
again if the link drops, and on a schedule if I ask.

## What this is

A tide station download (SPEC-0256, SPEC-0257) is a kind of download job (SPEC-0263): an area and a
source. It is of the category *currents and tides* (SPEC-0264). One asked for directly is kept as a
job while it runs (SPEC-0268).

## Acceptance criteria

1. **Given** a tide job, **then** it is kept with its area and source, listed after the engine is
   opened again, and held by what holds currents and tides. An area that is not one is refused.
2. **Given** a tide job is run, **then** the area's stations are fetched and kept as a download
   asked for directly keeps them.
3. **Given** the lists did not come, the server stopped answering, or no station could be kept though
   some failed, **then** the job is tried again. A request that cannot be done fails it. Anything
   else is complete, also where some stations are named as not kept.
4. **Given** a tide download started by hand, **then** criteria 1 to 6 of SPEC-0268 hold for it.
5. **Given** the tool, **then** `job add tides SOUTH WEST NORTH EAST [--source noaa|openwaters]`
   adds one and `jobs` lists it.

## Budgets

A run fetches every station of the area again (up to 500, two requests each); it does not continue.

## Out of scope

- Fetching only what changed: #1163 (size budget) covers what a repeat costs.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine/src/jobs/tests/tides.rs::a_tide_job_is_kept_and_held_as_currents_and_tides` | integration |
| 2 | `engine/src/jobs/tests/tides.rs::a_tide_job_keeps_the_stations` | integration |
| 3 | `engine/src/jobs/tests/tides.rs::what_a_tide_download_came_to` | unit |
| 4 | `engine/src/jobs/tests/tides.rs::a_tide_download_by_hand_is_kept_while_it_runs` | integration |
| 5 | `cli/tests/jobs.rs::a_tide_job_is_added_and_listed` | integration |
