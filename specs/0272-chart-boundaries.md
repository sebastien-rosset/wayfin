# SPEC-0272: Area boundaries and the safety contour in a chart picture

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0011, ADR-0014, ADR-0052
- **Issues:** #1173 (part of #712)

Not implemented: #1173

## User story

As a developer of the chart display, I want the picture of a cell (SPEC-0270) to draw the outlines
of areas and the safety contour, so that the line between safe and unsafe water can be seen.

## What this is

The chart store keeps, beside its pieces, the **edges** of each cell: every line between two nodes
once, and for each area or line feature the edges it runs along, with whether each is masked by the
producer or on the limit of the data. Portrayal gives the rules these edges and the features that
share each one, and draws the line instructions on them. The pieces, and everything that uses them,
are unchanged.

## Acceptance criteria

1. **Given** a cell with two areas that share an edge, **when** it is installed, **then** the store
   gives the edge once, used by both features, with each use's direction and flags.
2. **Given** a cell that is replaced or removed, **then** its edges are replaced or removed with it.
3. **Given** a depth area on one side of an edge below the safety contour and one on the other side
   not below it, **then** the picture draws the safety contour along that edge and along no edge
   with safe or unsafe water on both sides.
4. **Given** an area whose rules ask for an outline, **then** it is drawn along the area's edges, not
   along the cuts between its pieces.
5. **Given** an edge that is masked or on the limit of the data, **then** no outline is drawn on it.
6. **Given** any stored edge bytes, **then** reading them does not panic, and damaged bytes are
   refused with why.
7. **Given** a NOAA cell, **then** the picture draws its safety contour and area boundaries, and no
   drawing instruction is left out as an area boundary.

## Budgets

The growth of the chart store and of the time to install the NOAA harbour cells is measured and
reported in the pull request.

## Out of scope

- Symbols, line styles from the catalogue, patterns, soundings and text: #1174.
- More than one cell: #1175. A boundary is shared only within its cell.
