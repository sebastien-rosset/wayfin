# SPEC-0261: Importing and sampling water levels and currents

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0019, ADR-0007, ADR-0003, ADR-0014, ADR-0030
- **Issues:** #986 (tracker #988). Builds on SPEC-0220 and SPEC-0260.

## User story

As a skipper or racer, I want to import a current or water level forecast and ask what the stream and the
height of water will be at a place and time, so that I can plan with them offline.

## What this is

The forecast handle of SPEC-0220 also takes S-104 and S-111 files: importing, listing, sampling and
deleting are the same operations. A file is told apart from GRIB2 by its first bytes.

**Where the file is read.** In the engine, as a GRIB2 file is. Fetching is the download manager's work
(ADR-0051); reading the file that arrives is this spec's. A refusal, or a panic in the reader, fails
that import only. A reader that aborts the process or exhausts its memory would take the engine with
it: the limits and fuzzing of SPEC-0260 are what stand against that.

**A dataset** is one product of one area from one issue: the product, the area's name, the issue time,
and what qualifies the values (a current's depth and its kind; a water level's vertical datum). Files
that agree in all of these add to one dataset, as tiles of one forecast do. A file that gives no issue
time is taken as issued at its first time step.

**Samples** follow SPEC-0220: the qualities, the interpolation in space and time and the age of the run.

| Measure | Given as | Interpolated as |
| --- | --- | --- |
| Current | speed, m/s, and the direction it flows **towards** (set and drift), with its depth | eastward and northward components |
| Water level | metres above the dataset's vertical datum, with the datum's code | the height |

A water level is never converted to another datum, and gives no credit to a route check (#757).

The `cli` client's `forecast import FILE`, `forecasts`, `forecast at` and `forecast delete` cover them.

## Acceptance criteria

Not implemented: #986

1. **Given** an S-111 or S-104 file that SPEC-0260 reads, **when** it is imported, **then** its dataset
   is listed with its product, area name, issue time, depth or datum, times and area, and is there
   when the directory is opened again.
2. **Given** a grid point and a time step, **then** the sample is the file's value within one part in
   65,534 of its chunk's range.
3. **Given** a place between points or a time between steps, **then** the value follows SPEC-0220's
   rules. A point with no value is never read as zero.
4. **Given** a time outside the steps, **then** there is no value and the quality is "beyond horizon".
5. **Given** two issues, depths or datums of one area, **then** each is its own dataset.
6. **Given** a file that was imported before, **then** nothing is added. **Given** another tile of the
   same forecast, **then** it is added to the same dataset.
7. **Given** a file that SPEC-0260 refuses at any step, a panic in the reader, or a kill during the
   import, **then** none of that file is in the store, the caller is told why, and the engine runs on.
8. **Given** a data directory with GRIB2 forecasts, **then** their datasets and samples are unchanged.

## Budgets

`[timeline]`, as SPEC-0220. The pull request records the time to import NOAA's San Francisco Bay file.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 8 | to be written with the implementation | integration |

## Out of scope

- Downloading these files, later a job of the download manager (#1148): #986 covers files the user
  already has.
- Other S-100 codings and editions: #1142.
- Converting between vertical datums, and water levels in the route check: #757.
