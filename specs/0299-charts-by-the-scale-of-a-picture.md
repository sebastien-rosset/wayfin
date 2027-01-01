# SPEC-0299: Charts by the scale of a picture

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0011, ADR-0052
- **Issues:** #1175, #1264 (part of #712)

## User story

As a navigator, I want a picture to use the charts that suit its scale and to say where a chart is
enlarged beyond what it was made for, so that I neither lose the overview when I zoom out nor trust
a coarse chart as if it were detailed.

## What this is

A picture has a scale, taken at its middle on a screen of 96 pixels an inch. A cell has the scale
it was compiled for. The rules for enlargement are those of S-98 Annex C (C-12.1): an indication
whenever the picture is at a larger scale than the chart, and the pattern `OVERSC01` only where a
coarser chart fills in beside finer ones at twice its scale or more.

A cell suits a picture when the picture's scale denominator is at most four times the cell's and at
least half of it. The picture itself says the enlargement as a number; the command line prints it.

## Acceptance criteria

1. **Given** a picture at a larger scale than the cell seen at its middle, **then** the picture
   says how many times that cell is enlarged. It says nothing when the cell is not enlarged, when
   its scale is not known, or when no cell covers the middle.
2. **Given** a picture with cells of different scales, **then** where a coarser one is seen at
   twice its scale or more, it is marked with the overscale pattern, and the finer one is not.
3. **Given** cells of one scale, **then** no pattern is drawn however far they are enlarged.
4. **Given** places covered by a cell that suits the picture and one that does not, **then** the
   one that suits is seen. Of two that suit, the more detailed is seen.
5. **Given** places covered only by cells that do not suit, **then** the one whose scale is nearest
   the picture's, by ratio, is seen; a cell alone is always seen.
6. **Given** a cell seen over one more than three steps of the S-101 scale list coarser
   (S-98 C-12.1.4), **then** a line bounds the area the finer one covers.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Choosing the cells of an area without being told their names, and tiles: #1176.
- Showing the indication on a screen: #712.
