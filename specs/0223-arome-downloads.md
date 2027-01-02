# SPEC-0223: AROME downloads

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0038, ADR-0046, ADR-0003
- **Issues:** #982 (tracker #988). Builds on SPEC-0219 to SPEC-0222.

## User story

As a skipper or racer on a coast that AROME covers, I want its finer forecast, so that I see the winds
that a global model is too coarse for.

## What this is

The download of SPEC-0222 gains the model **AROME**, Météo-France's model of 0.025° (about 2.5 km):

| | |
| --- | --- |
| Area | 37.5° to 55.4° N, 12° W to 16° E |
| What it has | wind, gust, pressure, cloud, precipitation (SPEC-0305), cloud layers (SPEC-0355); no waves |
| Steps | 1, 3, 6 hours; 3 when not given |
| Furthest | 51 hours; 48 when not given |
| Runs | every 3 hours |

`cli` has `forecast download … --model arome`.

Météo-France publishes a run as packages of several hours and of many quantities over the whole area,
with no index. The engine reads the start of each message of a package (256 bytes) to find the next
one and what it holds, then asks for the messages wanted as byte ranges. It stops reading a package
once it has them. The cloud layers are in a second package (SP2), read the same way. It cuts the area
out as for ECMWF.

It reads `meteofrance-pnt.s3.rbx.io.cloud.ovh.net`, which needs no account. A run is kept there for
about two weeks.

**The gust** is the maximum of the hour before a forecast hour. Hour 0 has none.

**Attribution.** The data is under the Licence Ouverte 2.0, which asks for the source and the date. A
dataset of centre 84 or 85 is listed with "Source: Météo-France, Licence Ouverte 2.0" beside its run
time, and a download says so and that the area was cut from the whole field.

## Acceptance criteria

1. **Given** a request for AROME, **then** of each package only the starts of its messages, up to the
   last one wanted, and the byte ranges of the wanted messages are asked for.
2. **Given** complete answers, **then** every hour is imported as one dataset that holds only the area
   asked for and the grid points around it. An area that reaches past the model's keeps the part inside.
3. **Given** a run without the package of the last hour, **then** an older run is tried, up to four. A
   failed, cut off, oversized or wrong answer, a package that ends without a message wanted, a stop,
   progress and repeating a download are as in SPEC-0221, criteria 3, 4 and 8 to 10. A message over
   5 MB is too large.
4. **Given** waves only, a step or horizon not in the table, or an area that does not reach the
   model's, **then** it is refused before anything is asked. Wind and waves gives the wind.
5. **Given** a dataset of centre 84 or 85, **then** listing it gives the attribution.
6. **Given** a download, **then** one request is made at a time.
7. **Given** bytes that are not the start of a GRIB2 message, **then** reading the start of a message
   refuses them and never panics.

## Budgets

The reference download (10° by 10°, 48 h in steps of 3) is 41 MB received and about 2 minutes,
measured on 2026-12-31 from a cloud container, before cloud and precipitation; SPEC-0305 has the new size. The store then takes 23 MB.

## Tests

Messages of a small made-up grid, in the order and with the headers of Météo-France's packages, served
by a local server.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2, 6 | `engine/src/forecast/meteofrance/tests.rs::arome_is_downloaded_message_by_message_and_cut_to_the_area`, `engine/src/forecast/meteofrance/tests.rs::an_area_partly_outside_keeps_the_part_inside` | integration |
| 3 | `engine/src/forecast/meteofrance/tests.rs::a_bad_answer_ends_an_arome_download_there`, `engine/src/forecast/meteofrance/tests.rs::a_run_not_yet_published_gives_the_one_before`, `engine/src/forecast/meteofrance/tests.rs::an_arome_download_stops_and_repeats_as_others_do`, `engine/src/forecast/meteofrance/tests.rs::four_runs_are_tried_and_no_more`, `engine/src/forecast/meteofrance/tests.rs::another_run_than_asked_and_endless_or_whole_answers_are_refused` | integration |
| 4 | `engine/src/forecast/meteofrance/tests.rs::what_arome_cannot_do_asks_nothing`, `cli/src/forecast/tests.rs::arome_is_asked_48_hours_in_steps_of_3_when_not_said` | integration |
| 5 | `engine/src/forecast/meteofrance/tests.rs::arome_is_downloaded_message_by_message_and_cut_to_the_area` | integration |
| 7 | `ingest/src/grib/tests.rs::the_start_of_a_message_says_what_and_how_long_it_is`, `ingest/src/grib/tests.rs::the_start_of_a_message_is_refused_and_never_panics` | unit |

## Out of scope

- Trying a failed request again and stopping between requests are SPEC-0254.
- HRRR: #1108. ICON-EU: #1109. They need their grids turned into one of latitude and longitude.
- AROME's finer grid of 0.01° and its overseas areas: #1122. A screen: #987.
