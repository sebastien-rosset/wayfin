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
model that covers the area, the regular-grid tiles of the latest complete run that touch the area,
and imports them (SPEC-0261). It is a forecast operation of `engine-api` and a kind of download job
(SPEC-0263) of the category *currents and tides* (SPEC-0264).

**Models.** NOAA's fourteen: the bays and coasts (CBOFS, DBOFS, GoMOFS, NGOFS2, NYOFS, SFBOFS, TBOFS,
WCOFS), the Great Lakes (LEOFS, LMHOFS, LOOFS, LSOFS) and the global ocean model near North America
(RTOFS east and west). The engine holds the box each one's tiles lie in, so that a model far from the
area is not asked.

**Latest complete run.** A run is listed by its exchange catalogue (`CATALOG.XML`), which names each
tile and its box. A run whose catalogue is not there yet is still being published: the one before is
taken. Runs of the last three days are looked at.

**What is kept.** A tile that was kept before is not fetched again. Models are not blended or ranked:
each is its own dataset, as SPEC-0261 says.

NOAA calls these files a preliminary service for trying S-111. The client says which model each
dataset is from by its area name.

**Estimated size**, for the download budget (SPEC-0280): for each model whose box meets the area, the
square degrees they share times 4 MB (0.02 MB for WCOFS and RTOFS, whose grids are coarse).

The `cli` client gets `forecast currents SOUTH WEST NORTH EAST` and
`job add [...] currents SOUTH WEST NORTH EAST`.

## Acceptance criteria

Not implemented: #1221

1. **Given** an area that tiles of a model's latest complete run touch, **then** exactly those tiles
   are fetched and imported, and the report names each model with its run, the tiles kept and the
   bytes.
2. **Given** a latest run with no catalogue, **then** the one before is taken. **Given** none in
   three days, **then** that model is reported as failed.
3. **Given** an area no model covers, **then** the request is refused and nothing is asked. **Given**
   an area outside every tile of a model, **then** that model gives nothing and is not a failure.
4. **Given** a tile that fails (the request or the import), **then** the others are still fetched,
   the report says which and why, and the download is not complete. A tile kept before is not fetched
   again.
5. **Given** a caller that stops, **then** nothing more is asked and what was kept stays.
6. **Given** a current job, **then** it is kept with its area, held by what holds currents and tides
   or by the budget, tried again when it was not complete, and listed with its estimated size. A
   download started by hand is kept as a job while it runs (SPEC-0268).
7. **Given** a catalogue or listing that is damaged, too large, or names a file that is not a plain
   file name, **then** nothing is fetched from it and nothing panics (fuzz target).
8. **Given** the `cli` commands, **then** they download and add a job.

## Budgets

For each model near the area: a listing, a catalogue (up to 1 MB) and one request for each tile not
held. A tile is up to 1.5 MB and a run of San Francisco Bay 8 MB.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |

## Out of scope

- NOAA's water level files: only a sample is published.
- Puget Sound and other waters with no NOAA S-111 tiles of their own.
- Deleting old runs: #1061.
- Fetching when a new run is published: #1203.
- The whole-model and irregular-grid files: #1142.
