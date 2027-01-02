# SPEC-0305: Cloud cover and precipitation forecasts

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0046, ADR-0014, ADR-0023, ADR-0030
- **Issues:** part of #988. Builds on SPEC-0219 to SPEC-0225.

## User story

As a skipper or racer, I want to know how cloudy it will be and whether it will rain, at a place and
time, so that I can plan a passage around squalls, night visibility and comfort on watch.

## What this is

Two more measures of a forecast dataset.

| Measure | Value | Unit |
| --- | --- | --- |
| Cloud cover | the part of the sky that cloud of all heights covers, 0 to 1 | none |
| Precipitation | rain, snow and hail together, as liquid water, never negative | kg/m²/s |

1 kg/m² of water is 1 mm of depth, so 1 kg/m²/s is 3600 mm/h.

Precipitation is forecast in two ways. Some models give its **rate** at a time. Others give the
**total** since the start of the run (or of a shorter bucket), from which the engine takes the mean
rate between two totals.

## GRIB2

Added to the quantities of SPEC-0219 (discipline 0):

| Quantity | Category and number | Level | Time |
| --- | --- | --- | --- |
| Cloud cover, percent | 6/1 | surface or whole atmosphere | at one time |
| Cloud cover, 0 to 1 (ECMWF's own number) | 6/192, centre 98 | surface | at one time |
| Precipitation rate, kg/m²/s | 1/7 or 1/52 | surface | at one time |
| Total precipitation, kg/m² | 1/8 or 1/52 | surface | accumulated over an interval |

A mean over an interval of cloud or rate is not read. Cloud layers and the type of precipitation are
in SPEC-0355.

## Sampling

Cloud cover is interpolated as pressure is (SPEC-0220). So is a precipitation rate.

Where a dataset has no rate at the place, its totals give one. A total covers the interval from its
start to its end. The part of it after the latest earlier total of the same start is a **period**, and
the mean rate of the period is the difference of the totals over its length. It holds for the whole
period and is not interpolated. A total with no earlier one is a period of its own. Totals of
different grids are not taken from each other. At the time where
two periods meet, the one that ends there answers.

## Downloads

Cloud and precipitation come with the wind (`--wind`), from every model:

| Model | Cloud | Precipitation |
| --- | --- | --- |
| GFS, HRRR | `TCDC`, entire atmosphere | `PRATE`, rate |
| IFS | `tcc` | `tprate`, rate |
| AIFS | `tcc` | `tp`, total since the run |
| AROME | total cloud cover | total since the run; neither at hour 0 |
| ICON-EU | `CLCT` | `TOT_PREC`, total since the run |

The `cli` client prints cloud cover in percent and precipitation in mm/h.

## Acceptance criteria

1. **Given** cloud cover of the kinds under "GRIB2", **then** it is read as a part of 0 to 1, with the
   values ecCodes reads. A value a packing puts just outside is brought to 0 or 1.
2. **Given** a precipitation rate or total of the kinds under "GRIB2", **then** it is read in SI units
   with the values ecCodes reads, never below 0, a total with its interval.
3. **Given** total cloud at the level of a layer, cloud or rate as a mean over an interval, or a
   total that is not accumulated, **then** it is skipped and counted (SPEC-0219, criterion 6).
4. **Given** a dataset with cloud cover or precipitation, **then** it lists each once and samples it
   with its unit and quality.
5. **Given** a dataset with totals and no rate, **then** precipitation follows "Sampling": outside the
   first and last period it is beyond horizon, between periods that do not touch it is missing, and a
   total over no time is not kept.
6. **Given** a dataset with both, **then** the rate answers.
7. **Given** a download with the wind, **then** each model is asked for the fields of "Downloads", and
   an answer that lacks one is a failed answer (SPEC-0221, criterion 4). AROME is not asked for either
   at hour 0.
8. **Given** a download before it starts, **then** its estimated size includes these fields.

## Budgets

Measured on 2027-01-01 from a cloud container: the reference download of each model's spec with
cloud and precipitation. Before is what that spec recorded.

| Model | Before | Now |
| --- | --- | --- |
| GFS, wind and waves, 120 h in steps of 3 | 620 KB | 970 KB |
| HRRR, 18 h in steps of 3 | 5.5 MB | 6.4 MB |
| AROME, 48 h in steps of 3 | 41 MB | 59 MB |
| ICON-EU, 48 h in steps of 3 | 69 MB | 94 MB |
| IFS, wind only, 120 h in steps of 6 | | 70 MB |

Sampling the reference load of SPEC-0220, criterion 12: 11 µs for one place and time and 148 ms for
10,000, against 11 µs and 138 ms without this change.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ingest/src/grib/tests/sky.rs::gfs_cloud_and_precipitation_are_those_eccodes_reads`, `ingest/src/grib/tests/sky.rs::ifs_cloud_and_precipitation_are_those_eccodes_reads`, `ingest/src/grib/tests/sky.rs::aifs_cloud_and_precipitation_are_those_eccodes_reads`, `ingest/src/grib/tests/sky.rs::cloud_outside_zero_to_one_is_brought_inside` | unit |
| 2 | `ingest/src/grib/tests/sky.rs::rain_below_zero_is_none` and the three of criterion 1 | unit |
| 3 | `ingest/src/grib/tests/sky.rs::means_and_layers_are_skipped_and_counted`, `ingest/src/grib/tests/sky.rs::a_total_that_is_not_accumulated_is_skipped`, `ingest/src/grib/tests/sky.rs::another_quantity_accumulated_is_skipped` | unit |
| 4 | `envstore/src/sample/tests.rs::cloud_and_a_rate_are_interpolated_and_come_after_pressure`, `cli/tests/sky.rs::cloud_and_rain_are_imported_and_printed` | unit and integration |
| 5 | `envstore/src/sample/tests.rs::totals_give_the_mean_rate_of_each_period`, `envstore/src/sample/tests.rs::totals_of_other_starts_are_periods_of_their_own`, `envstore/src/sample/tests.rs::totals_never_give_rain_below_zero_or_over_no_time`, `envstore/src/sample/tests.rs::a_missing_total_gives_no_rate`, `envstore/src/sample/tests.rs::totals_of_two_grids_are_not_taken_from_each_other`, `engine/tests/forecast.rs::a_total_over_no_time_is_not_kept`, `engine/src/forecast/ecmwf/tests.rs::aifs_gives_wind_and_pressure` | unit and integration |
| 6 | `envstore/src/sample/tests.rs::a_rate_answers_before_a_total` | unit |
| 7 | `engine/src/forecast/ecmwf/tests.rs::an_answer_without_cloud_or_precipitation_is_refused`, `engine/src/forecast/nomads/tests.rs::the_newest_published_run_is_downloaded_and_kept`, `engine/src/forecast/hrrr/tests.rs::hrrr_is_downloaded_from_the_filter_and_cut_to_the_area`, `engine/src/forecast/dwd/tests.rs::icon_eu_is_downloaded_with_its_positions_and_cut_to_the_area`, `engine/src/forecast/ecmwf/tests.rs::aifs_gives_wind_and_pressure`, `engine/src/forecast/meteofrance/tests.rs::arome_is_downloaded_message_by_message_and_cut_to_the_area` | integration |
| 8 | `engine/src/jobs/size/tests.rs::a_forecast_is_estimated_by_its_source` | unit |

## Out of scope

- Low, middle and high cloud, the type of precipitation and visibility: SPEC-0355.
- Cloud and precipitation in GRIB edition 1 files and in the email request to Saildocs: #1281.
- Which icon stands for a sample, and any screen: #987.
