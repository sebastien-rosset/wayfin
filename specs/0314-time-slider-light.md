# SPEC-0314: the time slider's ruler shows dawn, day, dusk and night

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0004, ADR-0056
- **Issues:** #1279. Builds on SPEC-0310 and SPEC-0304.

## User story

As someone choosing when to arrive or leave, I want to see on the ruler when it is dark, so that I
do not plan an entrance at night without meaning to.

## What this is

- The ruler of SPEC-0310 is shaded by the light at the middle of the map, the place of the lanes
  (SPEC-0313), as `engine-api` `SunTimes::sun_events` gives it.
- The logic is `mapview::timeline::light`; `head` draws it.

## Acceptance criteria

1. **Given** a ruler, **then** it is shaded as night, dawn (civil dawn to sunrise), day and dusk
   (sunset to civil dusk). Nautical and astronomical twilight are night.
2. **Given** a place where the sun does not reach some of these heights, **then** the ruler has the
   light that is there; a civil twilight that neither begins nor ends on the ruler is twilight.
3. **Given** a band, **then** no name is written in it: the colours say which it is. Night also
   has a dark strip above it, so that colour is not the only sign.
4. **Given** a span longer than 10 days, **then** the ruler is not shaded.
5. **Given** the map is moved, **then** the light is that of its new middle once it stops, and the
   panel writes where that is, with or without lanes. With no date nothing is shaded.

## Design

`design/time-slider/screens/`: `Main`, `Phone`. Day colours.

## Budgets

None measured on a device: #1252.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5 | `mapview::timeline::light::tests` | unit |

The dark strip of criterion 3, and the drawing of criterion 5 as the map moves, are checked by hand and
screenshots on a desktop window.

## Out of scope

- The rest of #1279: tide turns, play, the keyboard, night colours, the clock's source.
- The light along a route: #1278.
