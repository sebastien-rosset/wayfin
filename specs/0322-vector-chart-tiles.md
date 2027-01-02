# SPEC-0322: Vector tiles of compiled charts

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014
- **Issues:** #1176

## User story

As a navigator, I want a chart to move on the screen without being worked out again for every
frame, so that panning and zooming keep up with my hand.

## What this is

Compiling a cell also cuts its geometry into the tiles of ADR-0006 and stores them beside its
features. Nothing draws them yet.

## Acceptance criteria

1. **Given** a cell of a compilation scale, **then** its finest level is the first whose 256th of a
   tile side is no more than 0.3 mm at that scale, and coarser levels follow two apart down to the
   first where the cell is no wider or taller than one tile. A cell so large that its finest level
   would take more than 4096 tiles has a coarser finest level.
2. **Given** an area, **then** each tile it reaches holds triangles that cover the part of it within
   the tile and a margin of 64 units, and nothing in its holes. A place is an integer of 4096 to the
   side of the tile.
3. **Given** the lines and areas of a cell, **then** each edge they run along is held once by each
   tile it crosses, cut there, with the distance along it from its start.
4. **Given** a level, **then** a line or an area's edge is moved by no more than one unit of it, and
   no feature is left out: an area too small for a triangle keeps its edges.
5. **Given** a point or a sounding, **then** the one tile of each level that it is in holds it.
6. **Given** a cell across the 180° meridian, **then** it has tiles on both sides of it.
7. **Given** a compiled cell, **then** the store holds its tiles, and they are replaced and removed
   with it in one transaction.
8. **Given** damaged bytes, **then** reading a tile fails and does not panic.

## Budgets

None of `goals/budgets.toml` applies to compiling. The size of the tiles and the time they add are
measured and stated in the pull request.

## Out of scope

- Drawing the tiles, and frame times: #1176.
