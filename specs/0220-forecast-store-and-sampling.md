# SPEC-0220: Forecast datasets and sampling

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0003, ADR-0014, ADR-0030
- **Issues:** #979 (tracker #988). Builds on SPEC-0219.

## User story

As a skipper or racer, I want to import a forecast and ask what the wind and sea will be at a place and
time, so that I can plan with it offline and know how old it is.

## What this is

A **forecast** handle, which `engine` opens on a data directory without starting a connection, as the
route library is (SPEC-0103). `engine-api` defines what it does.

| Operation | Group (ADR-0003) |
| --- | --- |
| list datasets; sample at a place and time; sample at a list of places and times | read |
| import a file; delete a dataset | change |

A **dataset** is what one run of one model gives for one ensemble member (ADR-0007): centre, model, run
time and member. It is never a file: importing more time steps or quantities of the same run adds to it.
A list entry holds the identity, the quantities, the area, the first and last valid times and the size.

A **sample** gives, for each dataset that covers the place and time, each quantity it has: wind and
gust as speed and the direction they come **from**, pressure, wave height, direction (from) and
period. Each answer has its unit, a quality, the dataset and the age of its run. Nothing is blended
between datasets (#10).

| Quality | Meaning |
| --- | --- |
| exact | on a grid point at a time step |
| interpolated | between points or steps |
| beyond horizon | after the last step or before the first: **no value** |
| missing | the dataset has no value there: **no value** |

The `cli` client gets `forecasts`, `forecast import FILE`, `forecast delete ID` and
`forecast at LAT LON [TIME]` (now, when no time is given), each after the optional `--data-dir`.

## Interpolation

- In space, from the four grid points around the place; in time, linear between the two steps.
- Wind is interpolated as its eastward and northward components (ADR-0007). Wave direction goes round
  the circle: 350° and 10° give 0°, not 180°.
- If the grid point nearest the place is missing, the value is missing. Otherwise missing points among
  the four are left out and the others' weights are scaled up.
- A value over an interval holds for the whole interval and is not interpolated in time.

## Acceptance criteria

1. **Given** an imported dataset, **when** the directory is opened again with no network, **then** it is
   listed and sampled as before.
2. **Given** a grid point and a time step, **then** the sample is the file's value within one part in
   65,534 of its chunk's range.
3. **Given** a place between points or a time between steps, **then** the value follows the rules of
   "Interpolation", and no result lies outside the values it was made from.
4. **Given** a time after the last step or before the first, **then** there is no value and the quality
   is "beyond horizon". The nearest step is never used in its place.
5. **Given** a place that no dataset covers, **then** the answer is empty. **Given** a grid that covers
   every longitude, **then** there is no seam between its last and first columns.
6. **Given** a sample, **then** it names the dataset and the age of its run.
7. **Given** two runs, two models or two members, **then** each is its own dataset and answers for
   itself.
8. **Given** a file that was imported before, **then** nothing is added. **Given** the same quantity and
   step of a dataset with other values, on a grid that has all of the old one's area and is no coarser,
   **then** the new ones replace the old, and the report says so. **Given** another area of the same step,
   **then** it is kept beside the old one. Where several cover a place, the finest answers, and of those
   the one imported last.
9. **Given** a file that SPEC-0219 refuses, or a kill during an import, **then** none of that file is in
   the store. A file with no quantity the engine reads is refused.
10. **Given** a deleted dataset, **then** it is no longer listed or sampled, and its space is used again
    or freed.
11. **Given** a database that cannot be read, or of another schema version, **then** every operation
    says so and no value is given.
12. **Given** the reference load of `[timeline]` in `goals/budgets.toml`, **then** the time to sample one
    place at one time, and 10,000 places and times, is measured by a benchmark.
13. **Given** an import that takes longer than 5 s, **when** a second import or a deletion is started
    meanwhile, **then** it waits and succeeds. It gives up after 5 minutes.

## Budgets

`[timeline]`: this spec records the sampling times; scrubbing is a UI budget (#987).

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `database/tests/forecast.rs::what_was_added_is_there_when_opened_again`, `database/tests/forecast.rs::a_dataset_is_listed_and_named_with_its_age`, `engine/tests/forecast.rs::an_imported_forecast_gives_the_files_values_when_opened_again`, `cli/tests/forecast.rs::a_forecast_is_imported_listed_and_sampled` | integration |
| 2 | `envstore/src/chunk/tests.rs::a_full_tile_comes_back_within_its_precision`, `envstore/src/chunk/tests.rs::a_constant_chunk_is_exact`, `envstore/src/chunk/tests.rs::what_is_not_a_number_is_missing`, `envstore/src/chunk/tests.rs::the_widest_range_does_not_overflow`, `envstore/src/chunk/tests.rs::there_is_nothing_outside_a_chunk`, `envstore/src/chunk/tests.rs::any_values_come_back_within_the_precision`, `envstore/src/grid/tests.rs::a_place_on_a_point_counts_that_point_alone`, `envstore/src/sample/tests.rs::a_grid_point_at_a_time_step_is_exact`, `envstore/src/sample/tests.rs::wind_is_given_as_the_direction_it_comes_from`, `envstore/src/sample/tests.rs::measures_are_in_order_and_an_uncovered_place_has_none`, `envstore/src/sample/tests.rs::a_value_that_cannot_be_read_is_an_error`, `database/tests/forecast.rs::each_point_of_a_large_field_keeps_its_value`, `engine/tests/forecast.rs::an_imported_forecast_gives_the_files_values_when_opened_again` | unit, property and integration |
| 3 | `envstore/src/grid/tests.rs::a_place_between_points_is_weighted_bilinearly`, `envstore/src/grid/tests.rs::a_stencil_stays_inside_any_grid`, `envstore/src/sample/tests.rs::between_points_and_steps_the_value_is_interpolated`, `envstore/src/sample/tests.rs::wind_is_interpolated_as_its_components`, `envstore/src/sample/tests.rs::a_wave_direction_goes_round_the_circle`, `envstore/src/sample/tests.rs::opposite_directions_do_not_give_a_number_that_is_none`, `envstore/src/sample/tests.rs::the_nearest_point_missing_is_missing`, `envstore/src/sample/tests.rs::another_missing_point_is_left_out`, `envstore/src/sample/tests.rs::a_wind_with_one_component_missing_is_missing`, `envstore/src/sample/tests.rs::a_step_missing_on_one_side_of_a_time_is_missing`, `envstore/src/sample/tests.rs::a_value_over_an_interval_is_not_interpolated`, `envstore/src/sample/tests.rs::a_gap_between_intervals_is_missing`, `envstore/src/sample/tests.rs::a_value_at_the_time_itself_comes_before_an_interval`, `envstore/src/sample/tests.rs::a_result_is_within_the_values_it_was_made_from`, `engine/tests/forecast.rs::land_is_missing_and_a_gust_holds_for_its_hour` | unit, property and integration |
| 4 | `envstore/src/sample/tests.rs::outside_the_steps_is_beyond_the_horizon`, `envstore/src/sample/tests.rs::a_gap_between_intervals_is_missing`, `database/tests/forecast.rs::what_is_outside_has_no_value`, `engine/tests/forecast.rs::land_is_missing_and_a_gust_holds_for_its_hour`, `cli/tests/forecast.rs::a_forecast_is_imported_listed_and_sampled` | unit and integration |
| 5 | `envstore/src/grid/tests.rs::a_place_outside_the_grid_is_not_covered`, `envstore/src/grid/tests.rs::a_grid_of_every_longitude_has_no_seam`, `envstore/src/grid/tests.rs::a_grid_across_the_antimeridian_covers_both_sides`, `envstore/src/grid/tests.rs::an_empty_grid_covers_nothing`, `envstore/src/grid/tests.rs::a_global_grid_covers_every_longitude`, `envstore/src/sample/tests.rs::measures_are_in_order_and_an_uncovered_place_has_none`, `database/tests/forecast.rs::what_is_outside_has_no_value`, `engine/tests/forecast.rs::a_deleted_forecast_is_not_sampled`, `cli/tests/forecast.rs::a_forecast_is_imported_listed_and_sampled` | unit, property and integration |
| 6 | `database/tests/forecast.rs::a_dataset_is_listed_and_named_with_its_age`, `engine/tests/forecast.rs::an_imported_forecast_gives_the_files_values_when_opened_again` | integration |
| 7 | `database/tests/forecast.rs::each_run_model_and_member_answers_for_itself`, `engine/tests/forecast.rs::a_file_is_added_once_and_other_values_replace` | integration |
| 8 | `database/tests/forecast.rs::a_field_is_kept_once_and_replaced_by_other_values`, `engine/tests/forecast.rs::a_file_is_added_once_and_other_values_replace`, `cli/tests/forecast.rs::a_forecast_is_deleted_and_what_cannot_be_done_fails` | integration |
| 9 | `database/tests/forecast.rs::an_add_that_fails_keeps_nothing_of_it`, `database/tests/forecast.rs::a_kill_during_an_add_keeps_nothing_of_it`, `engine/tests/forecast.rs::a_refused_file_leaves_nothing`, `cli/tests/forecast.rs::a_forecast_is_deleted_and_what_cannot_be_done_fails` | integration; fuzz target in `crates/engine/fuzz` |
| 10 | `database/tests/forecast.rs::a_deleted_dataset_is_gone_and_its_room_is_given_back`, `engine/tests/forecast.rs::a_deleted_forecast_is_not_sampled`, `cli/tests/forecast.rs::a_forecast_is_deleted_and_what_cannot_be_done_fails` | integration |
| 11 | `database/tests/forecast.rs::a_file_that_is_not_a_store_is_left_as_it_is`, `database/tests/forecast.rs::another_schema_version_is_unreadable`, `engine/tests/forecast.rs::a_store_that_cannot_be_read_is_said_to_be`, `cli/tests/forecast.rs::a_store_that_cannot_be_read_is_said_by_every_command` | integration |
| 12 | `envstore` benchmarks | benchmark |
| 13 | `database/tests/forecast.rs::another_writer_waits_for_a_long_import` | integration |

`envstore` holds the sampling and is pure (ADR-0014); `database` holds the chunks; `engine` puts them
together.

## Out of scope

- Downloads: #980, #981, #982. Requests by email: #983.
- Blending datasets and ranking them: #10. Observations: #11.
- Tides and currents: #985, #986.
- Deleting old runs by itself: datasets stay until deleted. A policy for it is #1061.
- Use by the router and the route check: #803, #757. A screen: #987.
