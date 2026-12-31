# SPEC-0262: one gate for every download request

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0038, ADR-0051
- **Issues:** #1149 (tracker #1148)

## User story

As a skipper, I want downloads that run at the same time to treat a server as one download would, so
that a service does not refuse the boat for asking too fast.

## What this is

Every HTTP request the engine makes passes one gate, shared by all its downloads.

- **One at a time.** One request is in flight per server (scheme, host and port). Another waits.
- **Apart.** Some servers ask for time between requests. Their starts are at least that far apart,
  whoever asks: 1 second for `nomads.ncep.noaa.gov`, 100 ms for `api.tidesandcurrents.noaa.gov`, none
  for the others.
- **Tried again.** The time zone file and the magnetic model are tried again as a forecast request is
  (SPEC-0254).

The gate is per process. Processes sharing a data directory are kept apart by the queue (#1151).

## Acceptance criteria

1. **Given** two downloads asking one server at once, **then** the second request starts only after
   the first is answered or has failed.
2. **Given** a server that asks for time between requests, **then** two starts are at least that far
   apart, also from different downloads.
3. **Given** two servers, **then** a request to one does not wait for a request to the other.
4. **Given** the time zone file or magnetic model request fails in a way that can pass (SPEC-0254),
   **then** it is made up to twice more, after 2 and 8 seconds.

## Budgets

A download alone asks as it did before: its own pauses already keep the gaps.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine/src/download.rs::two_downloads_ask_a_server_one_after_the_other`, `engine/src/download.rs::a_server_has_one_request_at_a_time` | integration, unit |
| 2 | `engine/src/download.rs::starts_are_kept_apart_whoever_asks`, `engine/src/download.rs::the_servers_that_ask_for_time_are_given_it` | unit |
| 3 | `engine/src/download.rs::another_server_is_not_waited_for` | unit |
| 4 | `engine/src/download.rs::a_small_file_is_tried_again_after_a_failure_that_can_pass` | unit |

## Out of scope

- A stop is not heard while a request waits for its server, at most the 5 minutes a request is given:
  #1151.
- `Retry-After`: #1135.
