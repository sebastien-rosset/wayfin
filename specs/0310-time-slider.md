# SPEC-0310: a time slider chooses the time the map is looked at

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0004, ADR-0056
- **Issues:** #1275

## User story

As someone planning or sailing a passage, I want to choose the time I am looking at and always see
how it differs from now, so that I can look ahead without mistaking the future for the present.

## What this is

- A slider at the bottom of the app's screen: the first part of the design in
  `design/time-slider/`. It has the ruler, the zoom, the chosen (view) time, now, and hiding.
- Its logic is `mapview::timeline`, with no UI; `head` draws it.
- The view time belongs to one screen. Nothing else reads it, and the engine is not told it.
- Nothing on the map depends on time yet, so choosing a time changes the slider and the frame only.
- `engine-api` `LocalTimes::offset_of` gives the offset of a named zone at an instant, so that the
  ruler is right across a change of daylight saving time.

## Acceptance criteria

1. **Given** the start, **then** the view time is now and follows it. **Given** a chosen time,
   **then** it stays while now moves on, until *Now* is chosen.
2. **Given** a drag of the ruler, **then** the time moves with it, to earlier when dragged to the
   right; **given** a tap, **then** the time under the pointer is chosen; **given** a step button,
   **then** the time moves by the step of the zoom: 15 min, 1 h, 3 h, 12 h or 7 days.
3. **Given** a time within 1/150 of the ruler's span of now, **then** it is now. No time further than
   366 days from now can be chosen.
4. **Given** any chosen time, **then** it lies a third from the left of the ruler.
5. **Given** the zoom buttons, a wheel or a pinch on the slider, **then** the ruler spans 6 hours,
   1 day, 3 days, 10 days or 1 year, the view time stays, and the map does not move. It starts at
   1 day.
6. **Given** a display zone, **then** the ruler's marks are at round times of that zone, named by
   hour and minute, by the date at midnight, or by the month on the year span, also across a change
   of daylight saving time.
7. **Given** now, **then** the slider shows it with the zone's offset. **Given** another view time,
   **then** it shows its date and time, how far it is from now and the same instant in UTC, in amber,
   with an amber frame round the window.
8. **Given** 8 seconds without input while the view time is now and the slider is not pinned,
   **then** it folds to a pill showing now; it never folds by itself otherwise. The user may fold it
   at any time. A folded slider away from now shows the view time and *Now*. A tap on the pill opens
   it.
9. **Given** an engine with no date, **then** the slider says the date is unknown and no time can be
   chosen.
10. **Given** a window narrower than 900 logical pixels, **then** the controls stack; every control
    is at least 44 pixels high, and the map's credit lies above the slider.
11. **Given** a named zone and an instant, **then** `LocalTimes::offset_of` gives the seconds that
    zone is ahead of UTC then, and nothing for a zone it does not know.

Not implemented: #1252, criteria 10

## Design

`design/time-slider/screens/`: `Main`, `Live`, `Phone`, `PhonePill`, `PhonePillAway`, `Season`.
Day colours. The parts of those screens not named above are in the issues under *Out of scope*.

## Budgets

None measured on a device: #1252.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 9 | `mapview::timeline::tests` | unit |
| 11 | `engine::local_time::tests` | unit |

The screen's part of criteria 5, 8 and 10 (which input reaches what, the 8 seconds, the tap on
the pill, the layouts) is checked by hand and screenshots on a desktop window; a pinch has not
been tried on a touch screen (#1252).

## Out of scope

- Lanes: SPEC-0311. Along a route: #1278.
- Light, tide turns, play, keyboard, night colours, the clock's source, dated chart features: #1279.
- The satellite-checked date: the screen has only the computer's clock (#1279).
- Drawing anything of the chosen time on the map.
