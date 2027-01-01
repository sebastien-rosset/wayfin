# SPEC-0290: a map view that every screen shares

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0056, ADR-0054, ADR-0053
- **Issues:** #1226 (the part below any screen)

## User story

As someone looking at the map on a phone or a computer, I want to drag and pinch it and see the
world and my waters, the same way on every device.

## What this is

- `mapview`: a camera over a Web Mercator world (the projection of phone maps), moved by drags and
  zooms, and the world map of SPEC-0286 as the drawing data of SPEC-0282.
- `chart-render` draws that data into a texture on a device it is given, so that a screen shows it
  without copying pixels through memory.

## Acceptance criteria

1. **Given** a screen's size, **then** a new camera shows as much of the world as fills the screen,
   with no blank beyond it; no zoom or drag takes it further out, past a pole or past its closest
   zoom, and a number that is not finite changes nothing.
2. **Given** a drag, **then** the map follows the finger, around the world across 180°. **Given** a
   zoom about a point, **then** the place under that point stays there.
3. **Given** a camera, **then** the area it asks the map for holds all of the screen, also across
   180°, and its level is the coarsest whose coast is within a pixel.
4. **Given** a map, **then** the picture has water behind, the land over it and the lakes over the
   land, also where the screen shows both sides of 180°; rings off the screen are left out.
5. **Given** names, **then** each is written at its place, the more important first, and one that
   would lie over an earlier one is left out.
6. **Given** a view that moves within what it has read, **then** the map is not read again; one that
   leaves it or changes level reads again. **Given** no map, **then** the picture is water alone and
   there is no credit; **given** one, the credit to show comes with the picture.
7. **Given** a device, **then** `chart-render` draws a picture into a texture of its size that a
   screen can show, with the pixels it would read back.

## Design

No screen: the app's screens are a further spec.

## Budgets

None yet. Building the picture is redone for each frame that moves; its time is to be measured on a
phone (#1226).

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 3 | `mapview::camera::tests` | unit, property |
| 4, 5 | `mapview::draw::tests` | unit |
| 6 | `mapview::view::tests` | unit |
| 7 | `chart-render/tests/render.rs` | golden image |

## Out of scope

- Charts over the world map, day, dusk and night as approved screens, and measuring frame times on a
  device: #1226.
