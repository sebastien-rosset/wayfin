# SPEC-0224: HRRR downloads and Lambert grids

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0038, ADR-0046, ADR-0003
- **Issues:** #1108 (tracker #988). Builds on SPEC-0219 to SPEC-0223.

## User story

As a skipper or racer on the coasts of the United States, I want NOAA's 3 km forecast, so that I see
the winds that a global model is too coarse for.

## What this is

Two things. A GRIB2 field on a **Lambert conformal grid** is now read, from a file or a download. And
the download gains the model **HRRR**:

| | |
| --- | --- |
| Area | The contiguous United States and its waters, about 21° to 53° N, 134° to 61° W |
| What it has | wind, gust, pressure, cloud, precipitation (SPEC-0305); no waves |
| Steps | 1, 3, 6 hours; 3 when not given |
| Furthest | 48 hours, from the runs of 00, 06, 12 and 18 UTC; up to 18 hours any hourly run; 18 when not given |

`cli` has `forecast download … --model hrrr`.

**Lambert grids.** The store keeps latitude and longitude grids, so a Lambert field is resampled when
it is read: each point of a grid of about the same spacing takes the value between the four file
points around it. A point outside the file's grid, or next to a missing value, is missing. Where the
file gives winds along the grid's axes, they are turned to true east and north. Read are grids on a
sphere (6000 to 7000 km), spaced 100 m to 100 km at a standard parallel, with parallels and first
latitude short of 89° north, scanned eastward and northward, not around the pole; others are
skipped as a grid not read. So is one that would take more than the limit of points once resampled,
or more than 8 for each point of the file (and 10,000 beside), so that a small file cannot ask for
much work. HRRR takes under 2.

The engine reads HRRR from NOAA's GRIB filter, which cuts the area. It asks for 0.1° more on each
side and cuts that off, so that the edges of the area have values.

Cloud layers, precipitation type and visibility come with the wind where the model publishes them
(SPEC-0355).

## Acceptance criteria

1. **Given** a Lambert field of a kind read, **then** it is read on a latitude and longitude grid
   whose values agree with the file's grid resampled, winds turned to true east and north, and points
   outside the file's grid missing.
2. **Given** a Lambert grid of a kind not read, or one too large when resampled, **then** its fields
   are skipped; damaged bytes never panic.
3. **Given** a request for HRRR, **then** the filter's address names the run, the hour, the fields and
   the area with its margin.
4. **Given** complete answers, **then** every hour is imported as one dataset holding the area asked
   for and the grid points around it.
5. **Given** a failed or wrong answer, a run not there, a stop and repeating, **then** SPEC-0221,
   criteria 3, 4 and 8 to 10 hold; more than 18 hours asks only the runs that go so far.
6. **Given** waves only, a step or horizon not in the table, or an area that does not reach HRRR's,
   **then** it is refused before anything is asked. Wind and waves gives the wind.

## Budgets

The reference download (10° by 10°, 18 h in steps of 3) is 5.5 MB received and 15 s, and the store
then takes 8 MB; 48 h is 13 MB. Measured on 2026-12-31 from a cloud container, before cloud and precipitation; SPEC-0305 has the new
size.

## Tests

A field recorded from the filter, resampled independently with PROJ and ecCodes
(`hrrr-lambert.expected-resampled`).

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ingest/src/grib/tests/lambert.rs::a_lambert_field_is_read_on_a_grid_of_latitude_and_longitude`, `ingest/src/grib/tests/lambert.rs::a_cone_through_two_parallels_is_read`, `ingest/src/grib/tests/lambert.rs::winds_not_along_the_axes_are_not_turned`, `ingest/src/grib/tests/lambert.rs::a_lambert_grid_across_the_antimeridian_is_read` | unit |
| 2 | `ingest/src/grib/tests/lambert.rs::a_lambert_grid_not_read_is_skipped`, `ingest/src/grib/tests/lambert.rs::a_lambert_grid_too_large_once_resampled_is_skipped`, `ingest/src/grib/tests/lambert.rs::damaged_lambert_messages_do_not_panic` | unit |
| 3, 4 | `engine/src/forecast/hrrr/tests.rs::hrrr_is_downloaded_from_the_filter_and_cut_to_the_area`, `engine/src/forecast/hrrr/tests.rs::an_area_past_hrrr_is_asked_up_to_its_edges` | integration |
| 5 | `engine/src/forecast/hrrr/tests.rs::a_long_hrrr_download_asks_only_the_runs_that_go_so_far`, `engine/src/forecast/hrrr/tests.rs::a_bad_answer_ends_an_hrrr_download_there`, `engine/src/forecast/hrrr/tests.rs::an_hrrr_download_stops_and_repeats_as_others_do` | integration |
| 6 | `engine/src/forecast/hrrr/tests.rs::what_hrrr_cannot_do_asks_nothing`, `cli/src/forecast/tests.rs::hrrr_is_asked_18_hours_in_steps_of_3_when_not_said` | integration |

## Out of scope

- HRRR Alaska: #1122. ICON-EU: #1109. A screen: #987.
- Polar stereographic and Mercator grids: SPEC-0341.
