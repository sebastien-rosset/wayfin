# SPEC-0350: Symbols and soundings of a compiled cell drawn with its tiles

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0012, ADR-0053
- **Issues:** #1341

## User story

As a navigator, I want the buoys, beacons, dangers and soundings on a chart that moves with my
hand, so that what I steer by is there while I pan and zoom.

## What this is

The second part of drawing from tiles (SPEC-0323): the point symbols that the portrayal rules give
the features of one cell, soundings among them. Each symbol that the cell uses is drawn once on the
graphics device, and stamped at each of its places.

## Acceptance criteria

1. **Given** a compiled cell and the catalogue, **then** each symbol that the rules give a feature
   is stamped at the position the rules give, or else at the feature's points and soundings, at a
   part of its lines, or inside its largest area, with its offset, rotation and scale. A symbol
   that the catalogue lacks is counted.
2. **Given** another view, **then** a symbol keeps its size in pixels and stays on its place.
3. **Given** symbols and areas or lines, **then** the one of higher display priority lies over the
   other, and a symbol over a fill or line of its priority.
4. **Given** other colours, **then** the symbols take them, and no geometry is put on the device
   again.
5. **Given** the display category and hidden layers of a request, or a date outside a feature's
   dates, **then** its symbols are left out as its areas and lines are.

## Budgets

`render.frame_time_p99_ms_pi5` (16.7 ms) and `render.target_fps_desktop` (120). The figures are in
the pull request.

## Out of scope

- A symbol of an area stays at one place inside the whole area, not the part that the view shows:
  #1368.
- Symbols along the catalogue's line styles and in area patterns, texts, scale minimum: #1368.
