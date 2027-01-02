# SPEC-0318: Layers of the map: time zones, and day and night

- **Charter job:** Plan, Navigate
- **Owner:** Sebastien Rosset
- **Decision records:** ADR-0056

## User story

As a sailor, I want to turn on time zones or day and night over the map, so that I can see them
where they matter and hide them otherwise.

## Acceptance criteria

1. Layers, in the menu, opens a list with a switch for each layer: time zones, day and night.
   Both are off at start. It is a side panel on a wide window and a sheet at the bottom on a narrow
   one. The layers add no button of their own to the screen.
2. With a layer off, the picture is as without this specification.
3. Time zones: boundary lines, open sea tinted, and labels with the time there, the offset and the
   difference from the boat's clock. When no line is in view, one note says the offset everywhere
   in view.
4. Day and night: each darker light is shaded darker, its boundaries are lines without names,
   and when nothing in view is darker than day a note says so.
5. Layers are drawn over land and water and under names.
6. Both follow the view time of the time slider. Neither changes the clock.
7. With no date known, a layer that is on draws nothing and says why.
8. The credit of the zone map is given in About once the map has been read, not over the chart.
9. With a layer on, a finger that rests on the map (or a right click) opens a card for the place:
   with time zones, its zone, time, offset, difference from the boat's clock, next change and a
   button that makes it the boat's clock; with day and night, the light there and when it next
   changes. A tap on the map puts the card away.
10. A tap, a drag and a pinch, with the fingers it leaves, never open the card.

## Design

`design/map-layers/`: `mockups/`, `screens/` and `prototypes/`.

## Out of scope

- Switches for chart parts, boats, routes and areas, views, route time marks, keeping the choice between
  starts and the night themes: the app does not draw those things yet, or keeps no settings of its own
  (#1302).
- Reading the zone map off the thread that draws (#1303).
