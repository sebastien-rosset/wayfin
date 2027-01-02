# SPEC-0281: downloading NOAA current forecasts

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051, ADR-0019, ADR-0038, ADR-0014, ADR-0023
- **Issues:** #1221 (tracker #988). Builds on SPEC-0261 and SPEC-0263.

## User story

As a skipper or racer in US waters, I want to name an area and get the current forecasts NOAA
publishes for it, so that I do not have to find and fetch the files myself.

## What this is

A **current download** is of one area. From NOAA's public S-111 files it fetches, for each forecast
model that covers the area, what the latest complete run has for the area, and imports it
(SPEC-0261). It is a forecast operation of `engine-api` and a kind of download job
(SPEC-0263) of the category *currents and tides* (SPEC-0264).

**Models.** NOAA's fourteen: the bays and coasts (CBOFS, DBOFS, GoMOFS, NGOFS2, NYOFS, SFBOFS, TBOFS,
WCOFS), the Great Lakes (LEOFS, LMHOFS, LOOFS, LSOFS) and the global ocean model near North America
(RTOFS east and west). The engine holds the box each one's tiles lie in, so that a model far from the
area is not asked.

**Tiles, and two exceptions.** NOAA cuts each model's regular grid into tiles, and a run's exchange
catalogue (`CATALOG.XML`) names each tile and its box: the tiles that touch the area are fetched.
LMHOFS (Lakes Michigan and Huron) and NGOFS2 (northern Gulf of Mexico) publish no catalogue, and a
tile's name does not say where it is: their one file of the whole model is fetched, and the part
around the area is kept.

**Latest complete run.** Runs of the last three days are looked at, the newest first. A run whose
catalogue (for the two, whose whole file) is not there yet is still being published: the one before
is taken.

**What is kept.** What was kept before for the same request is not fetched again. Models are not blended or ranked:
each is its own dataset, as SPEC-0261 says.

NOAA calls these files a preliminary service for trying S-111. The client says which model each
dataset is from by its area name.

**Estimated size**, for the download budget (SPEC-0280): for each model whose box meets the area, the
square degrees they share times 7 MB (0.02 MB for WCOFS and RTOFS, whose grids are coarse), and no
more than a whole run of the model; 125 MB for LMHOFS and 35 MB for NGOFS2.

The `cli` client gets `forecast currents SOUTH WEST NORTH EAST` and
`job add [...] currents SOUTH WEST NORTH EAST`.

## Acceptance criteria

1. **Given** an area that tiles of a model's latest complete run touch, **then** exactly those tiles
   are fetched and imported, and the report names each model with its run, the files kept and the
   bytes. **Given** LMHOFS or NGOFS2, **then** the whole file is fetched and only the part around the
   area is kept.
2. **Given** a latest run that is not all published, **then** the one before is taken. **Given** none in
   three days, **then** that model is reported as failed.
3. **Given** an area no model covers, **then** the request is refused and nothing is asked. **Given**
   an area outside every tile of a model, **then** that model gives nothing and is not a failure.
4. **Given** a file that fails (the request or the import), **then** the others are still fetched,
   the report says which and why, and the download is not complete. A file kept before is not fetched
   again.
5. **Given** a caller that stops, **then** nothing more is asked and what was kept stays.
6. **Given** a current job, **then** it is kept with its area, held by what holds currents and tides
   or by the budget, tried again when it was not complete, and listed with its estimated size. A
   download started by hand is kept as a job while it runs (SPEC-0268).
7. **Given** a catalogue or listing that is damaged, too large, or names a file that is not a plain
   file name, **then** nothing is fetched from it and nothing panics (fuzz target).
8. **Given** the `cli` commands, **then** they download and add a job.

## Budgets

For each model near the area: up to three listings, a catalogue (up to 1 MB) and one request for
each file not held. A tile is up to 1.5 MB, a run of San Francisco Bay 8 MB, and the whole files of
NGOFS2 and LMHOFS 34 and 123 MB.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | crates/engine/src/forecast/noaa/tests.rs::the_touching_tiles_of_the_latest_complete_run_are_kept_once | engine |
| 1 | crates/engine/src/forecast/noaa/tests.rs::a_whole_file_is_cut_to_the_area | engine |
| 2, 3 | crates/engine/src/forecast/noaa/tests.rs::no_run_is_a_failure_and_no_tile_is_not | engine |
| 3 | crates/engine/src/forecast/noaa/tests.rs::an_area_no_model_covers_is_refused_and_nothing_is_asked | engine |
| 4 | crates/engine/src/forecast/noaa/tests.rs::a_tile_that_fails_does_not_stop_the_others | engine |
| 5 | crates/engine/src/forecast/noaa/tests.rs::a_caller_that_stops_is_asked_no_more | engine |
| 6 | crates/engine/src/jobs/tests.rs::a_current_job_is_kept_held_and_estimated | engine |
| 4, 6 | crates/engine/src/jobs/tests.rs::a_current_job_with_a_failed_model_is_not_complete | unit |
| 7 | crates/engine/src/forecast/noaa/tests.rs::a_damaged_catalogue_fetches_nothing | engine |
| 7 | crates/ingest/fuzz/fuzz_targets/noaa_s111.rs | fuzz |
| 8 | crates/cli/tests/jobs.rs::a_current_job_is_added_and_listed | cli |
| 3, 8 | crates/cli/tests/forecast.rs::currents_where_no_model_is_are_refused | cli |

## Out of scope

- NOAA's water level files: only a sample is published.
- A model of Puget Sound and other inland waters: NOAA publishes no S-111 one, and the West Coast
  ocean model has only a few coarse points there (#1235).
- Removing old runs after a download: SPEC-0340.
- Fetching when a new run is published: #1203.
- The irregular-grid files: #1142.
