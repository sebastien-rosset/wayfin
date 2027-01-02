# SPEC-0256: tide and current stations from NOAA

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0038
- **Issues:** #985 (tracker #988).

## User story

As a skipper or racer, I want to fetch the tide and current stations of the waters I sail while I
have a connection, so that I have heights and streams there with none.

## What this is

A person asks for an area. The engine reads NOAA CO-OPS' lists of stations, fetches the constants of
each station in the area and keeps them in `tides.sqlite` in the data directory. From then on it
predicts with SPEC-0255, with no connection. NOAA's data is public domain and covers the United
States and its territories.

- A tide station gives the height above mean lower low water (MLLW), the datum of US charts: the mean
  level is mean sea level less MLLW.
- A current station gives the speed along the flood axis, positive flood, of its shallowest depth,
  and the direction of that axis.
- Only stations with constants of their own are fetched (subordinate stations: SPEC-0342; not weak and variable ones,
  and not the Great Lakes: #1342).

`engine-api` reads the stations in an area and the predictions of one (`TideRead`), and fetches
(`TideChange`). The tool has `tide download`, `tide stations` and `tide at`.

## Acceptance criteria

1. **Given** an area, **when** a person asks for it, **then** each tide station and current station
   in it that has constants of its own is fetched and kept, a station fetched before is replaced, and
   a current station is fetched once, at its shallowest depth. An area may cross the 180° meridian.
2. **Given** kept stations, **then** the stations in an area are read back with their name, place and
   kind (for a current, the flood direction and depth), after the engine is opened again.
3. **Given** a kept station and times, **then** the heights above MLLW, or the speeds along the flood
   axis, are those of SPEC-0255, and need no connection. An unknown station and more than 100,000
   times are refused.
4. **Given** a station whose constants cannot be fetched or used (a failed request, other units, an
   unknown constituent, a missing datum, no constituents), **then** it is named with the reason, what
   was kept of it before stays, and the other stations are fetched.
5. **Given** an area that is not one, or one with more than 500 stations, **then** it is refused and
   no station is fetched.
6. **Given** a download, **then** the caller is told how many stations are done of how many and may
   stop it; the stations already fetched are kept. A failure that can pass is tried again
   (SPEC-0254, after 2 s and 8 s), requests are 0.1 s apart, and after 3 stations in a row with no
   answer the download ends and says so.
7. The parser of NOAA's answers never panics, has a fuzz target, and refuses a station id that is not
   letters, digits and `_`, or a place that is not on the earth.
8. **Given** the tool, **then** `tide download`, `tide stations` and `tide at` do the above, and it
   says what it cannot do.
9. **Given** kept stations, **when** a client removes those of an area or the one of an id through
   `engine-api`, **then** they are gone, tide and current alike, and the number is given back; an
   unknown id and an area that is not one are refused.

## Tests

NOAA's answers for two stations, in `crates/engine/src/tides/testdata`, served by a local server.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2, 3 | `engine::tides::tests::stations_of_an_area_are_fetched_and_predicted` | integration |
| 4 | `engine::tides::tests::a_station_that_cannot_be_used_is_named_and_the_others_are_kept` | integration |
| 3, 5 | `engine::tides::tests::what_cannot_be_asked_is_refused` | integration |
| 6 | `engine::tides::tests::a_download_can_be_stopped` | integration |
| 1, 4 | `engine::tides::tests::a_second_download_replaces_what_it_can_and_keeps_the_rest` | integration |
| 4, 6 | `engine::tides::tests::a_busy_server_is_asked_again_and_a_silent_one_is_given_up` | integration |
| 5, 6 | `engine::tides::tests::too_many_stations_are_refused_and_the_lists_can_be_stopped` | integration |
| 7 | `engine::tides::noaa::tests::what_is_not_an_answer_is_refused`, fuzz `noaa_tides` | unit, fuzz |
| 8 | `cli/tests/tide.rs::the_tool_reads_the_stations_and_says_what_it_cannot` | integration |
| 9 | `engine::tides::tests::stations_are_removed_by_area_or_id` | integration |

## Out of scope

- Stations outside the United States (Open Waters' database, built from TICON-4): #1139.
- High and low water, slack water and maximum stream: SPEC-0300. Subordinate stations: SPEC-0342.
- Removing stations from the tool: a client does it through `engine-api`.
- A screen: #987.
