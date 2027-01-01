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

A high and a low (or two turns of a stream) next to each other that differ by less than 0.01 m or
m/s are a wiggle, and neither is an event.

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
2. **Wiggles under 0.01 m or m/s are left out.** Grand Isle's prediction has pairs of a high and a
   low 1 mm apart that NOAA does not list. Alternative: list every turn, which gives a crew tides
   that are not there. The number is from the five test stations; NOAA does not state its own rule.
3. **A span is at most 366 days.** A year of events is about 3,000 and is found from 90,000
   predictions. Alternative: no limit, which lets one call run for minutes. The number is one
   constant.

## Tests

NOAA's high and low waters for four tide stations and slacks and maxima for one current station, for
the days of SPEC-0255's predictions, in `crates/envstore/tests/data/tides`.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `envstore/tests/events.rs::high_and_low_waters_agree_with_noaas` | integration |
| 2 | `envstore/tests/events.rs::slacks_and_maxima_agree_with_noaas` | integration |
| 3 | `envstore/tests/events.rs::a_span_gives_what_is_in_it_in_order` | integration |
| 4 | `envstore/tests/events.rs::a_span_that_is_backwards_or_too_long_is_refused` | integration |
| 4, 5 | `engine::tides::tests::the_events_of_a_kept_station_are_read` | integration |
| 6 | `cli/tests/tide.rs::the_tool_lists_the_events`, `cli::tide::tests::events_are_asked_and_said` | integration, unit |

## Out of scope

- Subordinate stations (given only as offsets from another station): #1271.
- The direction of a stream that turns round rather than stops (NOAA gives a station one axis).
- A screen: #987.
