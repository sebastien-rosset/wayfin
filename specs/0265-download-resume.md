# SPEC-0265: a repeated forecast download continues, and a server's wait is kept

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0051
- **Issues:** #1135 (tracker #1148)

## User story

As a skipper paying for every byte, I want a download that was stopped or failed to fetch only what is
missing when it is run again.

## What this is

The forecast store remembers each forecast hour it has kept from a download: its model, part (wind or
waves), run, hour and area. A download of any model asks nothing for an hour it remembers, and counts
it as done. Deleting a forecast forgets its hours, so deleting it is how to fetch it again. A newer
run is still asked about first, and hours of an earlier run are not taken for it.

A server that answers 429 or 503 with `Retry-After` in seconds is left alone that long by every
download: up to 60 seconds a request waits; with longer, requests to it fail without being made until
the time has passed. The date form of `Retry-After` is not read.

## Acceptance criteria

1. **Given** a download that stopped or failed part way, **when** it is run again, **then** the hours
   already kept are not asked for and the download completes.
2. **Given** a complete download run again with no newer run published, **then** no kept hour is
   asked for, and the report gives the hours.
3. **Given** the forecast deleted, **then** its hours are asked for again.
4. **Given** another area, **then** the hours are asked for again.
5. **Given** a server that asks to be left alone for up to 60 seconds, **then** the next request to
   it starts no sooner.
6. **Given** a server that asks for longer, **then** requests to it fail at once until the time has
   passed.

## Budgets

A download of new data makes the same requests as before.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine/src/forecast/nomads/tests.rs::a_repeat_asks_only_for_what_a_failed_download_lacks` | integration |
| 2 and 3 | `engine/src/forecast/nomads/tests.rs::a_kept_hour_is_not_asked_for_until_its_forecast_is_deleted` | integration |
| 4 | `engine/src/forecast/nomads/tests.rs::another_area_is_asked_for` | integration |
| 5 | `engine/src/download.rs::a_server_that_asks_for_a_wait_is_given_it` | integration |
| 6 | `engine/src/download.rs::a_server_that_asks_for_long_is_not_asked` | integration |

## Out of scope

- Continuing a large file part way: chart downloads, #1155.
