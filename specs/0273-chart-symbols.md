# SPEC-0273: Point symbols and depth numbers in a chart picture

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0011, ADR-0014, ADR-0052
- **Issues:** #1174 (part of #712)

Not implemented: #1174

## User story

As a developer of the chart display, I want the picture of a cell (SPEC-0270) to draw the point
symbols that the rules ask for, so that buoys, lights, rocks, wrecks and soundings are seen.

## What this is

The catalogue's symbols are SVG drawings of a small kind: paths of straight lines, circles and
rectangles, coloured by the tokens of the colour profile. They are read from the catalogue directory
as they are asked for and drawn at their true size, at 96 pixels an inch. The rules draw depth
numbers as symbols, one for each digit, so soundings come with them. No font is needed.

A symbol goes where the rules say: at a position they give (soundings), at the feature's point, part
way along its line, or at a position inside its area. Scale minima are not applied, as before, so a
picture of a large area is crowded.

## Acceptance criteria

1. **Given** any symbol of the catalogue, **then** its paths, circles and rectangles are read with
   their colour tokens and widths, without the elements that only mark where it is.
2. **Given** any text as a symbol, **then** reading it does not panic.
3. **Given** a point feature or a sounding, **then** the picture draws its symbol at its position,
   in the colours of the palette.
4. **Given** an offset, a rotation or a scale factor, **then** the symbol is moved, turned and sized
   by them.
5. **Given** a symbol on a line or an area, **then** it is drawn part way along the line, or inside
   the area.
6. **Given** a symbol that the catalogue does not have, or one named as a path, **then** nothing is
   read from elsewhere, and the instruction is counted as left out.

## Budgets

None of `goals/budgets.toml` applies. The time to draw a NOAA harbour cell is reported in the pull
request.

## Out of scope

- Text, complex line styles and area patterns: #1192.
- Keeping symbols apart at small scales: scale minima and decluttering are for the display.
