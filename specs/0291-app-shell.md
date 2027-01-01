# SPEC-0291: the app shows the world map, on a computer and on Android

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0004, ADR-0056
- **Issues:** #1226, #1252

## User story

As someone who has just installed the app, I want to see the world and move to my waters, with a
finger or a mouse.

## What this is

- `head` holds the screens, in Slint, and is the desktop program: `head [--data-dir DIR]`.
- `head-android` is the Android entry point. The package carries the world map of SPEC-0286.
- The map view of SPEC-0290 in day colours, with a menu button. Its one entry, *About*, opens a
  screen with the map's credit and Slint's notice.

## Acceptance criteria

1. **Given** a data directory, **then** the screen shows its world map and the map's credit; with no
   map it says that none is installed, and with a damaged one why it cannot be read.
2. **Given** a drag, **then** the map follows it; **given** a wheel, **then** it zooms about the
   pointer; **given** a pinch, **then** it zooms by the change between the fingers and follows their
   middle.
3. **Given** a new window size or a turned phone, **then** the middle of the map stays.
4. **Given** the start, **then** the map's credit lies over the map, and folds away at the first
   touch, wheel or pinch, or after five seconds.
5. **Given** the menu, **when** *About* is chosen, **then** a screen shows the app's name, version and build commit, that it is not for navigation, the day
   the world map was built and its credit, the licence and Slint's notice, and closes again; while it is open, input does not move the map.
6. **Given** the Android SDK and NDK r30 or later, **when** `mise run build:android-app` runs, **then** it writes
   a signed package that installs, opens and does what criteria 1 to 5 say.

Not implemented: #1252, criteria 5 and 6

## Design

None yet: the menu and About are the platform's plain widgets, as the product owner asked. Further
screens need design frames first.

## Budgets

None measured on a device: #1252.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 4 | `head::controller::tests` | unit |

## Out of scope

- Charts, other controls, dusk and night: #1226, #1225.
- The phone's position, alert sounds: #1128, #1126.
- iOS: its shell and packaging, #1270.
