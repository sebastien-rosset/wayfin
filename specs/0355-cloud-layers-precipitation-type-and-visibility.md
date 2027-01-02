# SPEC-0355: Cloud layers, precipitation type and visibility forecasts

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0046, ADR-0014, ADR-0023, ADR-0030
- **Issues:** #1280. Builds on SPEC-0305.

## User story

As a skipper or racer, I want to know whether there will be fog, snow or freezing rain, and whether
cloud is a thin high veil or a low lid, so that I can plan a passage around what I will see and what
will settle on deck.

## What this is

Five more measures of a forecast dataset.

| Measure | Value | Unit |
| --- | --- | --- |
| Low, middle and high cloud cover | the part of the sky that cloud of that layer covers, 0 to 1 | none |
| Precipitation type | none, rain, freezing rain, snow, mixed rain and snow, or ice pellets | none |
| Visibility | how far one can see, never negative | m |

Where a layer begins and ends is the model's own choice and differs a little between models.
Freezing drizzle is freezing rain, drizzle is rain, wet snow is snow, and hail and graupel are ice
pellets.

## GRIB2

Added to the quantities of SPEC-0219 (discipline 0), all at one time:

| Quantity | Category and number | Level |
| --- | --- | --- |
| Low, middle, high cloud, percent | 6/3, 6/4, 6/5 | any of surface, isobaric, and NCEP's cloud layers 214, 224, 234 |
| Low, middle, high cloud, 0 to 1 (ECMWF's own numbers) | 6/193, 6/194, 6/195, centre 98 | surface |
| Low, middle, high cloud, percent (DWD's own number) | 6/22, centre 78 | the layer by its first surface: 800, 400 or 0 hPa |
| Visibility, m | 19/0 | surface |
| Precipitation type (code table 4.201) | 1/19 | surface |
| Categorical rain, freezing rain, ice pellets, snow (0 or 1) | 1/33 to 1/36, and NCEP's 1/192 to 1/195 | surface |
| Significant weather (DWD, WMO code 4677) | 19/25, centre 78 | surface |

A code that is not named below gives no value.

| Type | Code table 4.201 | Significant weather |
| --- | --- | --- |
| none | 0 | 0 to 49 |
| rain | 1, 2, 11 | 50 to 55, 58 to 65, 80 to 82, 95 |
| freezing rain | 3, 12 | 56, 57, 66, 67 |
| snow | 5, 6 | 70 to 78, 85, 86 |
| mixed | 4, 7 | 68, 69, 83, 84 |
| ice pellets | 8, 9, 10 | 79, 87 to 90, 96, 99 |

The categorical flags are put together into one type: freezing rain if that flag is set; else mixed
if more than one of the other three is; else the one that is set; else none.

A type is a code, not an amount. Where a grid is resampled (SPEC-0220, SPEC-0224, SPEC-0225), a type
or a flag is that of the nearest source point.

## Sampling

Cloud layers and visibility are interpolated as cloud cover is (SPEC-0305).

A type is not interpolated: it is that of the nearest grid point at the nearest time step, the later
step when two are as near. A dataset that has types uses them; one that has only flags puts them
together. A type whose four flags are not all there gives no value.

## Downloads

The new fields come with the wind (`--wind`), as cloud and rain do.

| Model | Cloud layers | Type | Visibility |
| --- | --- | --- | --- |
| GFS, HRRR | `LCDC`, `MCDC`, `HCDC` | `CRAIN`, `CFRZR`, `CICEP`, `CSNOW` | `VIS` |
| IFS | `lcc`, `mcc`, `hcc` | `ptype` | not published |
| AIFS | `lcc`, `mcc`, `hcc` | not published | not published |
| AROME | package SP2; not at hour 0 | not published | not published |
| ICON-EU | `CLCL`, `CLCM`, `CLCH` | `WW` | not published |

The `cli` client prints the layers in percent, the type in words and visibility in kilometres.

## Acceptance criteria

1. **Given** cloud layers and visibility of the kinds under "GRIB2", **then** they are read with the
   values ecCodes reads, layers as parts of 0 to 1 and visibility never below 0.
2. **Given** a precipitation type, a categorical flag or a significant weather code, **then** it is
   read as under "GRIB2".
3. **Given** one of these as a mean or other statistic over an interval, or a layer or visibility at
   a level not listed, **then** it is skipped and counted (SPEC-0219, criterion 6).
4. **Given** a grid that is resampled, **then** types and flags are those of the nearest source point.
5. **Given** a dataset with these quantities, **then** it lists each measure once and samples it with
   its unit and quality.
6. **Given** a dataset with types or flags, **then** the type follows "Sampling".
7. **Given** a download with the wind, **then** each model is asked for the fields of "Downloads", and
   an answer that lacks one is a failed answer (SPEC-0221, criterion 4).
8. **Given** a download before it starts, **then** its estimated size includes these fields.
9. **Given** `forecast at`, **then** the layers, type and visibility are printed as under "Downloads".

## Budgets

Measured on 2027-01-02 from a cloud container: the reference download of each model's spec with the
new fields (10° by 10°). Before is what SPEC-0305 recorded, or `-` where it recorded none.

| Model | Before | Now |
| --- | --- | --- |
| GFS, wind and waves, 120 h in steps of 3 | 970 KB | 1.9 MB |
| HRRR, 18 h in steps of 3 | 6.4 MB | 11 MB |
| AROME, 48 h in steps of 3 | 59 MB | 79 MB |
| ICON-EU, 48 h in steps of 3 | 94 MB | 146 MB |
| IFS, wind only, 120 h in steps of 6 | 70 MB | 120 MB |
| AIFS, wind only, 120 h in steps of 6 | - | 69 MB |

Sampling the reference load of SPEC-0220, criterion 12 (`cargo bench -p envstore --bench sampling`):
12 µs for one place and time and 152 ms for 10,000, against 11 µs and 154 ms without this change.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ingest/src/grib/tests/layers.rs::gfs_layers_visibility_and_flags_are_those_eccodes_reads`, `ingest/src/grib/tests/layers.rs::ifs_layers_and_type_are_those_eccodes_reads`, `ingest/src/grib/tests/layers.rs::aifs_layers_are_those_eccodes_reads`, `ingest/src/grib/tests/layers.rs::dwd_layers_are_told_apart_by_their_first_surface`, `ingest/src/grib/tests/layers.rs::visibility_below_zero_is_none` | unit |
| 2 | `ingest/src/grib/tests/layers.rs::precipitation_type_codes`, `ingest/src/grib/tests/layers.rs::significant_weather_codes` | unit |
| 3 | `ingest/src/grib/tests/layers.rs::other_levels_and_statistics_are_skipped` | unit |
| 4 | `ingest/src/grib/tests/cells.rs::a_type_of_cells_is_that_of_the_nearest_cell`, `ingest/src/grib/tests/projected.rs::a_type_on_a_projected_grid_is_that_of_the_nearest_point` | unit |
| 5 | `envstore/src/sample/tests.rs::layers_and_visibility_are_interpolated`, `cli/tests/layers.rs::layers_type_and_visibility_are_imported_and_printed` | unit and integration |
| 6 | `envstore/src/sample/tests.rs::a_type_is_not_interpolated`, `envstore/src/sample/tests.rs::flags_are_put_together_into_a_type`, `envstore/src/sample/tests.rs::a_missing_flag_gives_no_type_and_a_type_answers_before_flags` | unit |
| 7 | `engine/src/forecast/nomads/tests.rs::the_newest_published_run_is_downloaded_and_kept`, `engine/src/forecast/hrrr/tests.rs::hrrr_is_downloaded_from_the_filter_and_cut_to_the_area`, `engine/src/forecast/ecmwf/tests.rs::an_answer_without_cloud_or_precipitation_is_refused`, `engine/src/forecast/meteofrance/tests.rs::arome_is_downloaded_message_by_message_and_cut_to_the_area`, `engine/src/forecast/dwd/tests.rs::icon_eu_is_downloaded_with_its_positions_and_cut_to_the_area`, `engine/src/forecast/nomads/tests.rs::an_answer_without_visibility_or_a_flag_is_refused`, `engine/src/forecast/hrrr/tests.rs::a_bad_answer_ends_an_hrrr_download_there`, `engine/src/forecast/meteofrance/tests.rs::a_package_without_a_layer_of_cloud_is_refused` | integration |
| 8 | `engine/src/jobs/size/tests.rs::a_forecast_is_estimated_by_its_source` | unit |
| 9 | `cli/tests/layers.rs::layers_type_and_visibility_are_imported_and_printed` | integration |

## Out of scope

- A type derived from AROME's amounts of snow and graupel: #1356.
- Fog from significant weather codes 45 and 48 where there is no visibility: #1357.
- Any of these in GRIB edition 1 files and in the email request to Saildocs: #1281.
- Which icon stands for a sample, and the time slider's sky lane: #1277.
