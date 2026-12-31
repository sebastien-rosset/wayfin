# SPEC-0254: retry and stop within a forecast download

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0038
- **Issues:** #1107 (tracker #988). Changes SPEC-0221, criteria 4 and 8, for every model.

## User story

As a skipper on a poor connection, I want one failed request not to end a download, and a stop to be
obeyed at once, so that I neither pay for the same data twice nor wait for data I no longer want.

## What this is

**Tried again.** A request that fails in a way that can pass is made again, up to twice more: no
answer, an answer cut off, or status 429, 500, 502, 503 or 504. The engine waits 2 seconds before the
second try and 8 before the third. Any other failure is not tried again: another status, an answer
that is too large or not what was asked for, or a request that took the whole 5 minutes it is given.

**Stop.** One forecast hour can take many requests. The caller is now also told, with the count
unchanged, before each request after the first of an hour and before a request is made again, and can
stop there. A stop keeps the hours that are complete and is not a failure.

## Acceptance criteria

1. **Given** a request that fails once in a way that can pass, **then** it is made again and the
   download completes.
2. **Given** a request that keeps failing so, **then** it is made three times, 2 and 8 times the
   pause between requests apart, and then the hour fails as SPEC-0221, criterion 4 says.
3. **Given** any other failure, **then** the request is made once.
4. **Given** a stop while a request is waiting to be made again, or between the requests of one hour,
   **then** nothing more is asked, what was complete stays, and the report says it was stopped, with
   no failure.

## Budgets

A download without failures makes the same requests as before. A request that keeps failing adds 10
seconds of waiting, and the time its tries take: up to 20 seconds each where no connection opens.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `engine/src/forecast/ecmwf/tests.rs::a_failure_that_can_pass_is_tried_again` | integration |
| 2 | `engine/src/forecast/ecmwf/tests.rs::a_failure_that_stays_is_tried_three_times` | integration |
| 3 | `engine/src/forecast/ecmwf/tests.rs::a_failure_that_cannot_pass_is_asked_once`, `engine/src/download.rs::a_request_that_ran_out_its_time_is_not_tried_again` | integration, unit |
| 4 | `engine/src/forecast/ecmwf/tests.rs::a_stop_is_heard_between_requests`, `engine/src/forecast/ecmwf/tests.rs::a_stop_within_an_hour_keeps_the_hours_before_it` | integration |

## Out of scope

- Keeping what a stopped or failed download had of an unfinished hour, and fetching only what is
  missing when it is repeated: #1135.
- Waiting as long as a server's `Retry-After` asks: #1135.
