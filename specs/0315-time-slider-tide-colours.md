# SPEC-0315: the tide and current lanes are coloured and their turns are marked

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0004, ADR-0056
- **Issues:** #1279. Builds on SPEC-0313 and SPEC-0300.

## User story

As a skipper, I want to see at a glance when the tide turns and when the water is slack, so that I
can time a pass or an anchorage.

## What this is

Colours and marks on the tide and current lanes of SPEC-0313, from the predictions and from the
turns that `engine-api` `TideRead::events` gives. Times are written in the display zone.

## Acceptance criteria

1. **Given** a tide curve, **then** where the water rises it has one colour, and where it falls
   another, on the line and under it.
2. **Given** high and low water, **then** each is marked with ▲ or ▼ and its time, where marks are
   at least 50 pixels apart, and the lane's value names the next one after the view time.
3. **Given** a stream station, **then** flood has the colour of rising water and ebb that of falling
   water, on the curve or on the arrows. Each slack is marked with ◆ and its time, and the value
   names the next. A speed under an arrow that would
   cross a mark is left out.
4. **Given** a stream station, **then** where the water runs under 0.5 knots the lane is shaded.
5. **Given** a span too long for a curve (SPEC-0313), **then** there are no colours, marks or shade, and
   the value names no turn.

## Design

`design/time-slider/screens/Tides.png`. The lane is short, so it writes times and no heights or
greatest speeds.

## Budgets

None measured on a device: #1252.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5 | `mapview::timeline::lanes::tests` | unit |

The colours on the screen are checked by hand and screenshots.

## Out of scope

- The larger tide view of the design, with heights, greatest speeds and a height the boat needs:
  #1279.
