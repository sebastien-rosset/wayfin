# SPEC-0352: Area patterns of a compiled cell drawn with its tiles

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0012, ADR-0053
- **Issues:** #1341

## User story

As a navigator, I want the patterns that mark an area, such as foul ground, on a chart that moves
with my hand, so that I do not sail into it.

## What this is

The fourth part of drawing from tiles (SPEC-0323): the symbols that the portrayal rules repeat
over the areas of a cell.

## Acceptance criteria

1. **Given** a compiled cell and the catalogue, **then** each area that the rules give a pattern
   shows its symbol repeated on the pattern's lattice, inside the area only. A pattern that the
   catalogue lacks is counted.
2. **Given** another view or other colours, **then** the pattern keeps its size and spacing in
   pixels, takes the colours, and no geometry is put on the device again.
3. **Given** a pattern and fills or lines, **then** the one of higher display priority lies over
   the other, and a pattern over a fill and under a line of its priority.

## Out of scope

- A repeat wider than the distance to its neighbours is cut: #1341.
- The lattice is set from the corner of the cell's tiles, not from 0° east on the equator as in a
  picture, so that single repeats fall elsewhere than there: #1341.
