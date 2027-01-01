# SPEC-0300: high and low water, slack water and maximum stream

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0007, ADR-0014
- **Issues:** #1137 (tracker #988). Builds on SPEC-0255 and SPEC-0256.

## User story

As a skipper or racer, I want the times of high and low water, slack water and the strongest flood
and ebb, so that I can time a tide gate, a shallow entrance or an anchorage.

## What this is

The turns of the prediction of SPEC-0255 between two instants.

- A tide station gives **high water** and **low water**, each with its height.
- A current station gives **slack water**, where the stream along the flood axis passes zero, and
  **maximum flood** and **maximum ebb**, each with its speed. A current station whose stream does not
  turn has no slack. The weakest point between two maxima of the same direction is not an event.

A high, low or maximum is an event only where the water moves 0.01 m or m/s from it on both sides,
within 24 hours, before it goes beyond it; less is a wiggle. A slack is one only where the stream
reaches 0.005 m/s each way.

`engine-api` gives the events of a station (`TideRead::events`); the tool has `tide events`.

## Acceptance criteria

1. **Given** the constants of a tide station, **then** its high and low waters are those NOAA
   publishes, each within 15 minutes and 3 cm, and there are no others.
2. **Given** the constants of a current station, **then** its slacks, maximum floods and maximum ebbs
   are those NOAA publishes, each within 15 minutes and 0.05 m/s, and there are no others. Not compared,
   because NOAA lists some and not others: a second maximum under 0.12 m/s beside a stronger one of
   the same direction with no slack between, and what NOAA calls a slack where the stream does not
   pass zero.
3. **Given** two instants, **then** the events from the first to the last, both included, are given
   in order of time, and a span asked in parts gives the same events.
4. **Given** a span that is backwards or longer than 366 days, **then** it is refused. Any other span
   is answered, and a station whose water does not move has no events.
5. **Given** a kept station, **then** its events are read with the station, with no connection. An
   unknown station is refused.
6. **Given** the tool, **then** `tide events ID [TIME] [--hours N]` lists them from a time or now,
   for 24 hours unless told.
7. **Given** water that hardly moves, **then** its wiggles are not events: none where it moves less
   than 0.01 m or m/s, and no two highs or lows a day or less apart without the other between.

## Design

No UI. No new dependency. `envstore` finds the events: it looks every 6 minutes and narrows each
turn to a second. Two turns within 6 minutes of each other are not seen, which leaves out a wiggle
of the level, not a tide.

## Budgets

None in `goals/budgets.toml`.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The weakest point between two floods, or two ebbs, is not listed.** NOAA lists it, under the
   same name as a maximum. Alternative: list it as a minimum flood or ebb, which tells a racer when
   a stream that never turns is weakest. A crew reading "maximum ebb" at the weakest point would be
   misled; a kind can be added later.
2. **A wiggle is less than 0.01 m or m/s, looked for 24 hours each side.** Grand Isle's prediction
   has pairs of a high and a low 1 mm apart that NOAA does not list, and its smallest listed tide is
   18 mm. NOAA does not state its rule. Alternative: list every turn, which gives a crew tides that
   are not there. A microtidal water (Baltic, Mediterranean) can go days with no event, which is what
   it does; a smaller number lists more of it. One constant.
3. **A span is at most 366 days.** A year of events is about 3,000 and is found from 90,000
   predictions. Alternative: no limit, which lets one call run for minutes. The number is one
   constant.

## Tests

NOAA's high and low waters for four tide stations and slacks and maxima for one current station, for
the days of SPEC-0255's predictions, in `crates/envstore/tests/data/tides`. The first and last hour
of each run of days is not checked for events NOAA lacks, since its list is cut at midnight. Of the
101 events NOAA lists for the current station, 9 are not compared: 4 weakest points that are not
events here, and 5 weak ones that criterion 2 leaves out. The 0.12 m/s there is just above the
largest of them (0.111 m/s).

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `envstore/tests/events.rs::high_and_low_waters_agree_with_noaas` | integration |
| 2 | `envstore/tests/events.rs::slacks_and_maxima_agree_with_noaas` | integration |
| 2 | `envstore/tests/events.rs::a_stream_that_does_not_turn_has_no_slack` | integration |
| 3 | `envstore/tests/events.rs::a_span_gives_what_is_in_it_in_order`, `a_span_asked_day_by_day_gives_what_the_whole_gives` | integration |
| 7 | `envstore/tests/events.rs::wiggles_are_not_events` | integration |
| 2, 3, 7 | `envstore/tests/events.rs::the_events_are_those_of_the_prediction_looked_at_every_minute` | integration |
| 1, 2 | `envstore/tests/events.rs::a_turn_is_found_to_a_few_seconds` | integration |
| 4 | `envstore/tests/events.rs::a_span_that_is_backwards_or_too_long_is_refused` | integration |
| 4, 5 | `engine::tides::tests::the_events_of_a_kept_station_are_read` | integration |
| 6 | `cli/tests/tide.rs::the_tool_lists_the_events`, `cli::tide::tests::events_are_asked_and_said` | integration, unit |

## Out of scope

- Subordinate stations (given only as offsets from another station): #1271.
- The direction of a stream that turns round rather than stops (NOAA gives a station one axis).
- A screen: #987.
