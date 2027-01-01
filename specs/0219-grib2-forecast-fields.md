# SPEC-0219: GRIB2 forecast fields

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0046, ADR-0014, ADR-0023, ADR-0030
- **Issues:** #978 (tracker #988)

## User story

As a skipper, I want the engine to read the forecast files that the weather services publish, so that I
can use a forecast I already have, with no network.

## What this is

A decoder in `ingest` from the bytes of a GRIB2 file to **fields**. A field is one quantity on one grid
at one time, with what identifies it: originating centre, model (generating process), run time, ensemble
member (or none) and the valid time. A value that covers an interval, such as a largest gust, keeps the
interval's start and end. Storing and sampling fields is SPEC-0220.

## Quantities

GRIB2 discipline, category and number (code table 4.2). Values are in SI units, directions in radians.

| Quantity | Code | Level |
| --- | --- | --- |
| Wind, eastward and northward | 0/2/2 and 0/2/3 | 10 m above ground |
| Wind gust | 0/2/22 | surface or 10 m above ground |
| Pressure at mean sea level | 0/3/0 or 0/3/1 | mean sea level |
| Significant wave height, wind waves and swell together | 10/0/3 | water surface or mean sea level |
| Wave direction: primary or mean, each kept as its own | 10/0/10 or 10/0/14 | the same |
| Wave period: primary mean, mean or peak, each kept as its own | 10/0/11, 10/0/15 or 10/0/34 | the same |

## Grids

Regular latitude and longitude grids (template 3.0), in any scan order. A grid may start at any
longitude, cross the antimeridian or cover every longitude. Products at one time or over an interval,
with or without an ensemble member (templates 4.0, 4.1, 4.8, 4.11).

## Limits

| Limit | Value | Why |
| --- | --- | --- |
| Points in one field | 6,500,000 | a global 0.1° grid has 6,483,600 |
| Size of one file | 1 GiB | seven global 0.25° quantities over ten days are about 500 MB |

A file is decoded one field at a time: the memory in use does not grow with the number of fields.

## Acceptance criteria

1. **Given** fields of NOAA GFS, GFS-Wave and ECMWF open data, **then** their values, missing points,
   positions, times and identity are those that ecCodes reads, within 0.00001 of the unit, or the nearest
   32-bit float, which is how values are kept.
2. **Given** a field with complex packing (with or without spatial differencing), JPEG 2000, CCSDS,
   PNG or simple packing, **then** it is decoded.
3. **Given** a point that the file marks as missing, **then** it is missing in the field, never zero or
   another number.
4. **Given** any scan order, a grid that crosses the antimeridian or one that starts at 180°, **then**
   each value is at the position the file gives it.
5. **Given** wind components relative to the grid's axes, **then** on the grids above, whose axes are
   east and north, they are taken as they are. **Given** one component without the other for the same
   run, model, member, time (and interval) and grid, **then** neither is returned, and the report says
   so.
6. **Given** a quantity, level, grid or product outside the above, **then** that field is skipped, the
   rest are read, and the report counts what was skipped and why.
7. **Given** a file that is not GRIB, **then** it is refused and the reason
   says so (edition 1 is read, SPEC-0288).
8. **Given** a file that ends early, a message whose end is not where its length says, a section
   length that does not fit the message, a number of points over the limit or other than the grid's,
   or a file over the size limit, **then** the whole file is refused when it is opened. **Given**
   compressed data that does not give every value, or whose samples are not what section 5 says,
   **then** decoding that field fails, the file is refused and the caller keeps nothing of it.
9. **Given** any bytes, **then** nothing panics, and no allocation is larger than what the limit of
   points needs (fuzz target). A JPEG 2000 stream is read only as one tile part of one tile, one
   component, one layer, default precincts and code blocks of at least 32 by 32.
10. **Given** a message that holds several fields, or a field that repeats the bitmap of the one
    before, **then** each field is read.
11. **Given** a way of packing that is not read (integer values, another group splitting method or
    order of differencing, image samples that are not whole octets), or an interval whose value is
    not a mean, a maximum, a minimum or an accumulated total of precipitation (SPEC-0305), **then** that field is skipped and counted.
12. **Given** a value over an interval, **then** the field says whether it is the mean, the maximum
    or the minimum of it, or a total over it.
13. **Given** a constant field written with no groups, or a field with no point that has a value,
    **then** it is read.

## Budgets

No entry of `goals/budgets.toml` applies to decoding. The pull request records the time and peak memory
of decoding a global 0.25° field of each packing.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `ingest/src/grib/tests/variants.rs::reference_times_follow_the_gregorian_calendar`, `ingest/src/grib/tests/reading.rs::gfs_atmosphere_fields_are_those_eccodes_reads`, `ingest/src/grib/tests/reading.rs::gfs_wave_fields_are_those_eccodes_reads`, `ingest/src/grib/tests/reading.rs::ecmwf_atmosphere_fields_are_those_eccodes_reads`, `ingest/src/grib/tests/reading.rs::ecmwf_wave_fields_are_those_eccodes_reads`, `ingest/src/grib/tests/reading.rs::an_ensemble_member_is_kept`, `ingest/src/grib/tests/reading.rs::an_ensemble_member_over_an_interval_has_both`, `ingest/src/grib/tests/reading.rs::each_quantity_of_the_table_is_read_at_its_levels`, `ingest/src/grib/tests/reading.rs::the_valid_time_follows_the_unit_of_the_forecast_time`, `ingest/src/grib/tests/reading.rs::every_field_of_a_message_that_holds_several_is_read` | unit |
| 2 | `ingest/src/grib/tests/reading.rs::simple_packing_is_decoded`, `ingest/src/grib/tests/reading.rs::complex_packing_is_decoded`, `ingest/src/grib/tests/reading.rs::complex_packing_with_spatial_differencing_is_decoded`, `ingest/src/grib/tests/reading.rs::jpeg_2000_packing_is_decoded`, `ingest/src/grib/tests/reading.rs::ccsds_packing_is_decoded`, `ingest/src/grib/tests/reading.rs::png_packing_is_decoded`, `ingest/src/grib/tests/reading.rs::a_constant_field_of_no_data_bits_is_decoded` | unit |
| 3 | `ingest/src/grib/tests/reading.rs::points_the_bitmap_leaves_out_are_missing`, `ingest/src/grib/tests/reading.rs::points_complex_packing_marks_as_missing_are_missing`, `ingest/src/grib/tests/reading.rs::a_repeated_bitmap_marks_the_same_points_missing`, `ingest/src/grib/tests/reading.rs::missing_points_follow_the_scan_order` | unit |
| 4 | `ingest/src/grib/tests/variants.rs::a_single_row_or_column_takes_its_step_from_the_increment`, `ingest/src/grib/tests/reading.rs::every_scanning_mode_puts_each_value_at_its_position`, `ingest/src/grib/tests/reading.rs::a_grid_across_the_antimeridian_keeps_its_positions`, `ingest/src/grib/tests/reading.rs::a_grid_that_starts_at_180_degrees_has_its_west_at_minus_180`, `ingest/src/grib/tests/reading.rs::a_grid_across_the_zero_meridian_keeps_its_positions`, `ingest/src/grib/tests/reading.rs::a_grid_that_covers_every_longitude_keeps_its_positions`, `ingest/src/grib/tests/reading.rs::a_grid_has_positions_for_its_own_points_only`, `ingest/src/grib/tests/reading.rs::a_file_scanned_south_to_north_puts_each_value_at_its_position`, `ingest/src/grib/tests/reading.rs::a_file_scanned_east_to_west_puts_each_value_at_its_position`, `ingest/src/grib/tests/reading.rs::a_file_scanned_in_both_reverse_directions_puts_each_value_at_its_position` | unit |
| 5 | `ingest/src/grib/tests/reading.rs::wind_relative_to_the_grid_is_taken_as_it_is`, `ingest/src/grib/tests/reading.rs::one_wind_component_without_the_other_is_not_returned`, `ingest/src/grib/tests/reading.rs::wind_components_that_do_not_belong_together_are_not_paired`, `ingest/src/grib/tests/reading.rs::wind_components_pair_wherever_they_are_in_the_file` | unit |
| 6 | `ingest/src/grib/tests/skipping.rs::a_temperature_between_the_winds_is_skipped_and_counted`, `ingest/src/grib/tests/skipping.rs::a_quantity_of_another_discipline_is_skipped`, `ingest/src/grib/tests/skipping.rs::a_quantity_at_another_level_is_skipped`, `ingest/src/grib/tests/skipping.rs::a_lambert_grid_is_skipped`, `ingest/src/grib/tests/skipping.rs::another_grid_template_is_skipped`, `ingest/src/grib/tests/skipping.rs::another_product_template_is_skipped`, `ingest/src/grib/tests/skipping.rs::another_packing_is_skipped`, `ingest/src/grib/tests/skipping.rs::the_report_counts_each_reason` | unit |
| 7 | `ingest/src/grib/tests/skipping.rs::a_file_that_is_not_grib_is_refused_as_not_grib` | unit |
| 8 | `ingest/src/grib/tests/variants.rs::a_message_of_no_sections_is_refused`, `ingest/src/grib/tests/hostile.rs::a_file_that_ends_early_is_refused`, `ingest/src/grib/tests/hostile.rs::a_message_that_does_not_end_where_its_length_says_is_refused`, `ingest/src/grib/tests/hostile.rs::a_section_length_that_does_not_fit_the_message_is_refused`, `ingest/src/grib/tests/hostile.rs::a_number_of_points_other_than_the_grid_is_refused`, `ingest/src/grib/tests/hostile.rs::a_grid_whose_rows_times_columns_overflows_is_refused`, `ingest/src/grib/tests/hostile.rs::the_limit_of_points_is_6_500_000`, `ingest/src/grib/tests/hostile.rs::a_global_tenth_degree_grid_is_within_the_limits`, `ingest/src/grib/tests/hostile.rs::a_field_over_a_smaller_limit_of_points_is_refused`, `ingest/src/grib/tests/hostile.rs::a_file_over_the_size_limit_is_refused`, `ingest/src/grib/tests/variants.rs::samples_that_do_not_fit_section_5_are_refused`, `ingest/src/grib/tests/variants.rs::a_bitmap_that_does_not_cover_the_grid_is_refused`, `ingest/src/grib/tests/variants.rs::a_grid_with_impossible_positions_is_refused`, `ingest/src/grib/tests/variants.rs::sections_out_of_order_are_refused`, `ingest/src/grib/tests/variants.rs::an_impossible_reference_time_is_refused` | unit |
| 9 | `ingest/src/grib/tests/variants.rs::ccsds_parameters_are_those_the_unpacking_takes`, `ingest/src/grib/tests/variants.rs::a_jpeg_2000_header_is_checked_item_by_item`, `ingest/src/grib/tests/variants.rs::a_png_header_is_checked_item_by_item`, `ingest/src/grib/tests/hostile.rs::changed_bytes_never_panic`, `ingest/src/grib/tests/hostile.rs::cut_bytes_never_panic`, `ingest/src/grib/tests/hostile.rs::any_declared_length_never_panics`, `ingest/src/grib/tests/hostile.rs::rearranged_sections_never_panic`, `ingest/src/grib/tests/hostile.rs::any_bytes_never_panic`, `ingest/src/grib/tests/hostile.rs::absurd_packing_parameters_do_not_panic`, `ingest/src/grib/tests/hostile.rs::an_image_that_claims_to_be_huge_is_refused`, `ingest/src/grib/tests/hostile.rs::data_that_is_too_short_for_its_points_is_refused`, `ingest/src/grib/tests/variants.rs::a_jpeg_2000_stream_with_layers_or_precincts_is_refused` | unit and property; fuzz target in `crates/ingest/fuzz` |
| 10 | `ingest/src/grib/tests/reading.rs::every_field_of_a_message_that_holds_several_is_read`, `ingest/src/grib/tests/reading.rs::a_repeated_bitmap_marks_the_same_points_missing`, `ingest/src/grib/tests/variants.rs::a_bitmap_is_counted_once_for_all_the_fields_that_use_it` | unit |
| 11 | `ingest/src/grib/tests/variants.rs::an_unsupported_way_of_packing_is_skipped`, `ingest/src/grib/tests/variants.rs::the_statistic_of_an_interval_is_kept`, `ingest/src/grib/tests/variants.rs::a_grid_that_is_not_plain_is_skipped`, `ingest/src/grib/tests/variants.rs::a_bitmap_defined_elsewhere_is_skipped` | unit |
| 12 | `ingest/src/grib/tests/variants.rs::the_statistic_of_an_interval_is_kept` | unit |
| 13 | `ingest/src/grib/tests/variants.rs::a_constant_field_follows_every_octet_of_its_bitmap`, `ingest/src/grib/tests/variants.rs::a_field_of_no_groups_with_data_is_refused`, `ingest/src/grib/tests/variants.rs::a_complex_packed_field_of_no_groups_is_constant`, `ingest/src/grib/tests/variants.rs::a_bitmap_applies_to_a_field_of_no_groups` | unit |

The real fields are cut to a small area to keep the files small, and their source and licence are
recorded as for other third-party data.

## Out of scope

- GRIB1: #984. Lambert grids are read by SPEC-0224; polar stereographic and Mercator: #1118.
- Cloud cover and precipitation: SPEC-0305. Other quantities (temperature, currents, sea
  temperature): added when a spec needs them,
  tracked in #988.
