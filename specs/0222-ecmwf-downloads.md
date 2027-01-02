# SPEC-0222: ECMWF open data downloads

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0038, ADR-0046, ADR-0003
- **Issues:** #981 (tracker #988). Builds on SPEC-0219, SPEC-0220 and SPEC-0221.

## User story

As a skipper or racer, I want the ECMWF forecasts beside the GFS ones, so that I can see where the models
agree.

## What this is

The download of SPEC-0221 gains a **model**:

| Model | What it has | Steps | Furthest |
| --- | --- | --- | --- |
| GFS (when not given) | wind, gust, pressure, cloud, precipitation, waves | 1, 3, 6, 12 | 384 h |
| IFS (ECMWF) | wind, gust, pressure, cloud, precipitation, waves | 3, 6, 12; 3 only up to 144 h | 360 h; runs of 06 and 18 UTC only 144 h |
| AIFS (ECMWF's machine-learned model) | wind, pressure, cloud, precipitation | 6, 12 | 360 h |

For IFS and AIFS the step when not given is 6 hours. Waves are not asked of AIFS: it has none. `cli` has
`forecast download … --model gfs|ifs|aifs`.

ECMWF cannot cut out an area. Each forecast hour has an index of where every global field lies in its
file; the engine asks for the index, then for the byte ranges of the quantities wanted, cuts the area
out and keeps that. The area kept reaches the grid points around the area asked for, so that any place
in it can be sampled. A field is about 0.6 MB to receive whatever the area.

It reads ECMWF's copy on Google Cloud (`storage.googleapis.com/ecmwf-open-data`), which needs no
account and keeps runs longer than the four days of ECMWF's own server.

**The gust of IFS** is the maximum of the hour before a forecast hour (three hours before from 93 to
144 h), so between those times it is missing.

**Attribution.** ECMWF open data is CC BY 4.0. A dataset of centre 98 is listed with
"Contains ECMWF open data (www.ecmwf.int), CC BY 4.0", also when it came from a file; a download says so
and that the area was cut from the global fields.

Cloud layers, precipitation type and visibility come with the wind where the model publishes them
(SPEC-0355).

## Acceptance criteria

1. **Given** a request for IFS or AIFS, **then** the addresses asked are the index of the run and hour
   and exactly the byte ranges of the quantities asked for.
2. **Given** complete answers, **then** every hour is imported, each model run is one dataset, and it
   holds only the area asked for and the grid points around it, also across the antimeridian and
   Greenwich. A sample in the area is as in the global field. A maximum over no time, which ECMWF
   writes as the gust of hour 0, is not kept, also from a file.
3. **Given** a run without the last hour, a failed, cut off, oversized or wrong answer, a stop, progress
   and repeating a download, **then** SPEC-0221, criteria 3, 4 and 8 to 10 hold. A missing index (404)
   means the run is not there; an index that lacks a quantity or cannot be read is a failed answer. A
   field over 5 MB or an index over 1 MB is too large. The gust is `10fg`, or `10fg3` from 93 to
   144 h.
4. **Given** a request the model cannot do (AIFS waves only, a step or horizon not in the table),
   **then** it is refused before anything is asked. AIFS with wind and waves gives the wind.
5. **Given** a dataset of centre 98, **then** listing it gives the attribution.
6. **Given** a download, **then** one request is made at a time.

## Budgets

The reference download (10° by 10°, wind and waves, 120 h in steps of 6, IFS) is 93 MB received and
28 s, measured on 2026-12-31 from a cloud container, before cloud and precipitation (SPEC-0305). The store then takes 0.75 MB.

## Tests

Index answers and fields recorded from ECMWF's copy, served by a local server. The fields are cut down
to a small grid so that the repository does not hold global ones.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine/src/forecast/ecmwf/tests.rs::ifs_is_downloaded_by_byte_range_and_cut_to_the_area` | integration |
| 2 | `engine/src/forecast/ecmwf/tests.rs::ifs_is_downloaded_by_byte_range_and_cut_to_the_area`, `envstore/src/grid/tests.rs::a_part_of_a_field_holds_the_area_and_the_points_around_it`, `envstore/src/grid/tests.rs::any_part_of_a_field_keeps_its_values` | integration |
| 3 | `engine/src/forecast/ecmwf/tests.rs::a_bad_answer_ends_its_model_there`, `engine/src/forecast/ecmwf/tests.rs::a_long_ifs_download_asks_only_the_runs_that_go_so_far`, `engine/src/forecast/ecmwf/tests.rs::a_gust_of_three_hours_is_the_gust`, `engine/src/forecast/ecmwf/tests.rs::the_same_ecmwf_download_again_leaves_the_store_as_it_was`, `engine/src/forecast/ecmwf/tests.rs::an_ecmwf_download_stops_and_refuses_as_a_gfs_one_does` | integration |
| 4 | `engine/src/forecast/ecmwf/tests.rs::what_a_model_cannot_do_asks_nothing`, `engine/src/forecast/ecmwf/tests.rs::aifs_gives_wind_and_pressure` | integration |
| 5 and 6 | `engine/src/forecast/ecmwf/tests.rs::ifs_is_downloaded_by_byte_range_and_cut_to_the_area` | integration |

## Out of scope

- Ensembles (ENS, AIFS ENS): #2.
- Choosing what to download for a passage: #1064.
- Regional models: #982. A screen: #987.
- Removing old runs after a download: SPEC-0340.
