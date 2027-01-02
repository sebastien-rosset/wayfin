# SPEC-0354: Light legs and arcs, and line styles, drawn with the tiles

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006
- **Issues:** #1341

## User story

As a navigator, I want the sectors of a light, and the lines of cables and other dangers to
anchoring, on a chart that moves with my hand, so that I can use them while I pan and zoom.

## What this is

The lines that the portrayal rules draw about a light, and the line styles of the catalogue, for
the features of one cell drawn from tiles (SPEC-0323).

## Acceptance criteria

1. **Given** a light with legs and arcs whose size is on the screen, **then** they keep that size
   about the light in every view, dashed as the rules say, and a text at the end of a leg is there.
2. **Given** a leg whose length is on the ground, **then** it reaches that far at every zoom.
3. **Given** an edge with a line style of the catalogue, **then** its dashes and symbols are laid
   along it, their spacing as in a picture at twice the size of the tiles' level, so that it varies
   with the zoom by no more than two times.

## Out of scope

- Line styles whose spacing stays the same at every zoom, and a text at the end of a leg whose
  length is on the ground: #1341.
