# SPEC-0221: GFS and GFS-Wave downloads

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0038, ADR-0046, ADR-0003, ADR-0028
- **Issues:** #980 (tracker #988). Builds on SPEC-0219 and SPEC-0220.

## User story

As a skipper or racer, I want to download the wind and waves for the waters I will sail, so that I have
a recent forecast offline without finding and copying files.

## What this is

A change operation on the forecasts of SPEC-0220. A request holds:

| Field | Meaning | When not given |
| --- | --- | --- |
| area | south, west, north and east, in degrees; west may be greater than east across the antimeridian | required |
| what | wind (10 m wind, gust, pressure at sea level: GFS 0.25°), waves (height, primary direction and period: GFS-Wave 0.25°), or both | both |
| hours | how far ahead of the run, at most 384 | 120 |
| step | hours between forecast times: 1, 3, 6 or 12; 1 only up to 120 hours | 3 |

It asks NOAA's NOMADS GRIB filter, which cuts the area and the chosen quantities out of a model's file,
one answer for each model and forecast hour. Each answer is imported as a file is (SPEC-0220), so it can
be sampled as soon as it has arrived.

The `cli` client gets `forecast download SOUTH WEST NORTH EAST`, with `--wind`, `--waves`,
`--hours N` and `--step H`.

**The run** is the newest one that has the last hour asked for. GFS runs at 00, 06, 12 and 18 UTC. The
engine tries the newest run that could exist by its clock, then up to three before it. It asks for
the last hour first, and imports that answer only when all the hours before it are in.

**Longitudes** are sent from 0 to 360, with the east edge as the west edge plus the width, so that an
area across the antimeridian or across Greenwich is one request.

## Acceptance criteria

1. **Given** a request, **then** each address asks for exactly the area, quantities, run and forecast
   hour, and longitudes follow "What this is".
2. **Given** complete answers, **then** every hour asked for is imported, the report gives the run of
   each model, the hours kept and the bytes received, and each model's run is one dataset. GFS numbers
   hour 0 as an analysis and the others as forecasts; they are one run, also when a file is imported.
3. **Given** that the newest run does not have the last hour yet, **then** the run before it is taken,
   and nothing of the newer one is kept. **Given** that none of four runs has it, **then** the download
   fails and says so.
4. **Given** an answer that fails, is cut off, is not GRIB2, is not of the run and hour asked for, or is
   larger than 20 MB, **then** none of it is kept, no later hour of that model is asked for, and the
   report says which hour failed and why. The hours before it stay, so the dataset ends where the data
   ends. The other model is still asked for.
5. **Given** a request out of range (south not below north, neither wind nor waves, hours over 384 or
   not a multiple of the step, a step not allowed), **then** it is refused before anything is asked.
6. **Given** no request, **then** nothing is downloaded (ADR-0038).
7. **Given** any download, **then** requests are at least one second apart, one at a time.
8. **Given** a download in progress, **then** the caller is told after each answer how many are done of
   how many, and can stop it. What has arrived stays.
9. **Given** the same request again with the same run published, **then** the store is as before.
10. **Given** a download in progress, **then** the forecasts already kept can still be listed and sampled.

## Budgets

The bytes and time of one reference download (a 10° by 10° area, wind and waves, 120 hours in steps of
3) are measured and written here when implemented.

## Tests

Answers recorded from NOMADS, served by a local server: complete, failed, cut off and oversized.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine/src/forecast/nomads/tests.rs::the_newest_published_run_is_downloaded_and_kept`, `engine/src/forecast/nomads/tests.rs::longitudes_are_sent_from_0_to_360` | integration |
| 2 and 3 | `engine/src/forecast/nomads/tests.rs::the_newest_published_run_is_downloaded_and_kept`, `engine/src/forecast/nomads/tests.rs::no_run_with_the_last_hour_is_said` | integration |
| 4 | `engine/src/forecast/nomads/tests.rs::a_failed_answer_ends_its_model_there`, `engine/src/forecast/nomads/tests.rs::an_answer_that_is_not_what_was_asked_for_is_not_kept` | integration |
| 5 | `engine/src/forecast/nomads/tests.rs::a_request_out_of_range_asks_nothing`, `cli/tests/forecast.rs::a_download_out_of_range_is_refused` | integration |
| 6 and 7 | `engine/src/forecast/nomads/tests.rs::requests_are_apart` | integration |
| 8 and 10 | `engine/src/forecast/nomads/tests.rs::the_caller_follows_and_stops_a_download` | integration |
| 9 | `engine/src/forecast/nomads/tests.rs::the_same_download_again_leaves_the_store_as_it_was` | integration |

## Out of scope

- ECMWF: #981. Regional models: #982. Requests by email: #983.
- Deleting old runs by itself: runs stay until deleted. #1061.
- Fetching only the hours that a stopped download lacks: a new request fetches all of them again.
- A screen: #987.
