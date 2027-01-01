# SPEC-0270: A picture of a chart cell, by the IHO portrayal rules

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0011, ADR-0014, ADR-0052
- **Issues:** #1172 (part of #712)

## User story

As a developer of the chart display, I want a picture of a compiled chart cell drawn by the IHO
portrayal rules, so that the rules and our chart model can be judged before there is a screen.

## What this is

The first step of drawing charts. A client of `engine-api` names an installed cell and a portrayal
catalogue directory and gets what the picture holds, which `chart draw` writes as PNG (SPEC-0282): area fills and simple lines, north up, in Web Mercator. Symbols,
soundings, text, area patterns and complex line styles are **not** drawn, so the picture says nothing
about rocks, wrecks, buoys or lights and must not be used to navigate. It is not a screen. Scale
minima are not applied: every feature of the cell is portrayed whatever the size.

## The request

| Part | Default |
| --- | --- |
| cell name | required |
| catalogue directory (holds `Rules/` and `ColorProfiles/`) | required |
| area | the box of the cell's features |
| width in pixels, 16 to 4096; the height follows from the area, at most 4096 | 1024 |
| palette: day, dusk or night | day |
| safety contour, safety depth, shallow contour, deep contour, four depth shades | the catalogue's |

## The answer

The drawing data, how many features were drawn, how many drawing instructions of each kind were left out, and
how many features the rules could not portray (the rules' default symbology is used for those).

## Acceptance criteria

1. **Given** the rules' drawing instructions, **then** priority, display plane, viewing group, colour
   fill and simple line style are read, and every drawing instruction that is not drawn is counted
   by its name.
2. **Given** any text as drawing instructions or as a colour profile, **then** reading it does not
   panic, and a damaged profile is refused with why.
3. **Given** depth areas, land and coastline, **then** the rules give the fill and line colours of the
   catalogue: shallow and deep water by the safety contour, two or four shades, land, coastline.
4. **Given** a feature that the rules cannot portray, **then** it is counted and the others are
   portrayed.
5. **Given** rules that read a file outside their directory, run a program, or go on without end,
   **then** they are refused or stopped, and the request fails with why.
6. **Given** a picture, **then** the pixel at a position inside an area has its fill colour in the
   chosen palette, a later drawing priority lies over an earlier one, and a pixel where the cell
   charts nothing has the colour of no data.
7. **Given** a store with a NOAA cell and the catalogue, **when** a client asks for its picture
   through `engine-api`, **then** it gets what the picture of the asked width holds and the counts, and the store is
   unchanged.
8. **Given** another safety contour or palette, **then** the next picture changes and no chart is
   compiled again.
9. **Given** a cell that is not installed, a directory without rules, or a size out of range, **then**
   the request is refused with why.

## Budgets

None of `goals/budgets.toml` applies to a headless picture. The time it takes for a NOAA harbour cell
is reported in the pull request, not limited.

## Out of scope

- Symbols, soundings, text, area patterns and complex line styles: #1174.
- Area boundaries and the safety contour line, which need shared and masked edges: #1173.
- More than one cell, overscale and no-data marks: #1175.
- Drawing on the GPU and compiled tiles: #1176.
- Any window or screen, and overlays such as AIS, routes and own ship.
