# SPEC-0320: the map turns, by two fingers or by the keyboard

- **Charter job:** Plan, Navigate
- **Owner:** Sebastien Rosset
- **Decision records:** ADR-0004, ADR-0056
- **Issues:** #1226

## User story

As someone at the helm or the chart table, I want to turn the map the way my boat or my passage
lies, with two fingers where there is a touch screen and with the keyboard where there is none, and
I want to see at once that north is no longer up and get it back.

## What this is

- The camera of `mapview` (SPEC-0290) gains a bearing: the true direction that is up on the screen.
- `head` turns and zooms it by a two-finger gesture and by the keyboard, with the shortcuts that
  each system's users know.
- The bearing belongs to one screen and is not kept between starts.

## Acceptance criteria

1. **Given** a turn about a point, **then** the place under that point stays there, north on the
   screen goes the same way round, drags still take the map with the finger and zooms still hold
   their point. A number that is not finite changes nothing.
2. **Given** a turned map, **then** it shows no blank beyond a pole and the world is never narrower
   than the screen, zooming in as far as that takes; the area it asks the map for holds all of the
   screen, and land that the turned screen shows is drawn. Names stay level.
3. **Given** two fingers that twist, **then** the map turns with them about their middle once they
   have twisted 10°, without a jump, while it zooms and follows them as before. A smaller twist,
   as a pinch has by accident, turns nothing. **Given** a gesture that turned the map and leaves it
   within 5° of north, **then** north is up.
4. **Given** a keyboard, **then** the map turns by 15° with Option and an arrow on macOS and iOS,
   and Shift and an arrow elsewhere: right is clockwise. North is up again with Shift, Command and
   the up arrow on Apple's systems, and with `N` everywhere. `+` and `-` zoom about the middle,
   also with Command or Control. No input needs a touch screen. While *About* is open, no key
   moves the map.
5. **Given** a map that is not north up, **then** a compass shows where north is, also while the
   controls are hidden (SPEC-0319), and a tap on it puts north up. With north up there is no
   compass.

Not implemented: #1252, criteria 5

## Design

No frames: a round button beside the menu button with a needle to north, as map apps have it. It is
there only while the map is turned.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2 | `mapview::camera::tests::turning` | unit, property |
| 3, 4 | `head::controller::tests::turning` | unit |

The screen's part of criteria 4 and 5 (which key reaches the map, the compass) is checked on a
desktop window; two fingers on a touch screen have not been tried (#1252).

## Out of scope

- A time zone label in sight on a turned map: a zone is labelled at the middle of its part of the
  box around the screen, which may lie off it (SPEC-0318): #1310.
- Heading up and course up, which turn the map by itself; turning with a mouse; moving the map by
  the keyboard: #1311.
- Turning by a trackpad on Windows and Linux, whose windowing reports no such gesture: #1312.
- iOS: its shell and packaging, #1270.
