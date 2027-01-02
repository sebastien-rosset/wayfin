# SPEC-0225: ICON-EU downloads and triangular grids

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0038, ADR-0046, ADR-0003
- **Issues:** #1109 (tracker #988). Builds on SPEC-0219 to SPEC-0224.

## User story

As a skipper or racer in European waters, I want the German weather service's forecast, so that I can
compare it with the global models and see more of the coast.

## What this is

Two things. A GRIB2 field on an **unstructured grid** (grid template 101, as DWD's ICON models use) is
now read when the positions of its cells come with it. And the download gains the model **ICON-EU**:

| | |
| --- | --- |
| Area | Europe and its waters, about 29.5° to 70.5° N, 23.5° W to 62.5° E |
| What it has | wind, gust, pressure, cloud, precipitation (SPEC-0305); no waves |
| Steps | 1, 3, 6 hours; 3 when not given |
| Furthest | 120 hours, from the runs of 00, 06, 12 and 18 UTC; up to 51 hours any run (every 3 hours); 48 when not given |

`cli` has `forecast download … --model icon-eu`.

**Triangular grids.** Such a field gives one value for each cell and no positions. The positions are
two more GRIB2 fields, the latitude and the longitude of each cell's centre (discipline 0, category
191, numbers 1 and 2), naming the same grid. Where a file holds both, its fields on that grid are read
on a grid of latitude and longitude: the step is the power of two of a degree nearest to the spacing
of the cells, and each point takes the three nearest cells weighted by the inverse square of their
distance. A point with no cell within 1.5 times the spacing is missing. A direction is weighted through its sine
and cosine. Where a file has no positions,
those fields are skipped as a grid not read. So are grids of more than 6.5 million cells or points, of
more than 8 points for each cell (and 10,000 beside), around the world, with cells more than a degree
apart, or with more than 64 cells in one place. At most 4 such grids are read from a file.

The engine reads DWD's open data (`opendata.dwd.de/weather/nwp/v1`), which publishes each quantity and
hour as a file of the whole domain, and the positions once for each run. It fetches them as they are,
resamples them and keeps the area asked for. Each download fetches the positions again (1.5 MB).

**The gust** is the maximum of the hour before a forecast hour. Hour 0 has none.

**Attribution.** The data is CC BY 4.0. A dataset of centre 78 is listed with
"Source: Deutscher Wetterdienst, CC BY 4.0", and a download says so and that the fields were resampled
and cut.

Cloud layers, precipitation type and visibility come with the wind where the model publishes them
(SPEC-0355).

## Acceptance criteria

1. **Given** fields on an unstructured grid with the positions of its cells, **then** they are read on a
   latitude and longitude grid whose values agree with the cells resampled, and points far from any
   cell are missing. The positions are not returned as fields.
2. **Given** such fields without positions, with positions of another grid or count, or of a grid
   outside the limits, **then** they are skipped; damaged bytes never panic.
3. **Given** a request for ICON-EU, **then** the files asked are the cells' positions once and the run,
   quantity and hour of each field.
4. **Given** complete answers, **then** every hour is imported as one dataset holding the area asked
   for and the grid points around it.
5. **Given** a failed, wrong or oversized answer, a run not there, a stop and repeating, **then**
   SPEC-0221, criteria 3, 4 and 8 to 10 hold; more than 51 hours asks only the runs that go so far.
   A file over 5 MB is too large.
6. **Given** waves only, a step or horizon not in the table, or an area that does not reach ICON-EU's,
   **then** it is refused before anything is asked. Wind and waves gives the wind.
7. **Given** a dataset of centre 78, **then** listing it gives the attribution.

## Budgets

The reference download (10° by 10°, 48 h in steps of 3) is 69 MB received and 35 s, and the store
then takes 4 MB. Measured on 2026-12-31 from a cloud container.
Before cloud and precipitation; SPEC-0305 has the new size.

## Tests

About a thousand cells of a run of ICON-EU with their positions (`icon-cells.grib2`), resampled
independently (`icon-cells.expected-resampled`), and served by a local server for the downloads.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ingest/src/grib/tests/cells.rs::fields_of_cells_are_read_on_a_grid_of_latitude_and_longitude`, `ingest/src/grib/tests/cells.rs::cells_across_the_antimeridian_are_one_grid`, `ingest/src/grib/tests/cells.rs::a_direction_is_resampled_around_north` | unit |
| 2 | `ingest/src/grib/tests/cells.rs::fields_of_cells_without_their_positions_are_skipped`, `ingest/src/grib/tests/cells.rs::grids_of_cells_outside_the_limits_are_skipped`, `ingest/src/grib/tests/cells.rs::no_more_than_four_grids_of_cells_are_placed`, `ingest/src/grib/tests/cells.rs::damaged_cell_messages_do_not_panic` | unit |
| 3, 4, 7 | `engine/src/forecast/dwd/tests.rs::icon_eu_is_downloaded_with_its_positions_and_cut_to_the_area` | integration |
| 5 | `engine/src/forecast/dwd/tests.rs::a_long_icon_download_asks_only_the_runs_that_go_so_far`, `engine/src/forecast/dwd/tests.rs::a_bad_answer_ends_an_icon_download_there`, `engine/src/forecast/dwd/tests.rs::an_icon_download_stops_and_repeats_as_others_do` | integration |
| 6 | `engine/src/forecast/dwd/tests.rs::what_icon_eu_cannot_do_asks_nothing`, `cli/src/forecast/tests.rs::icon_eu_is_asked_48_hours_in_steps_of_3_when_not_said` | integration |

## Out of scope

- ICON global and ICON-D2: #1122. A screen: #987.
