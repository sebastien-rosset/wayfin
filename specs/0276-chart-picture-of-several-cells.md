# SPEC-0276: A chart picture of several cells

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0011, ADR-0052
- **Issues:** part of #1175 (part of #712)

## User story

As a developer of the chart display, I want one picture of neighbouring and overlapping cells, so
that a passage that crosses cells is drawn whole, with the most detailed chart wherever there is
one.

## What this is

The request names the cells. They are drawn from the smallest compilation scale to the largest.
Before a cell is drawn, the places it says it covers are cleared, so nothing of a less detailed
cell is seen through or beside its data. A cell without a compilation scale counts as the least
detailed; cells of one scale are drawn in the order of their names.

A symbol of a less detailed cell at the edge of a finer one may be cut by it.

## Acceptance criteria

1. **Given** several installed cells, **then** one picture shows them all, over the box of all
   their features when no area is given.
2. **Given** places covered by two cells, **then** only the more detailed cell is seen there,
   whatever the order they are named in, and the other is seen where the finer has no coverage.
3. **Given** a cell named twice, **then** it is drawn once.
4. **Given** a cell that is not installed, **then** the answer says which, and no picture is drawn.
5. **Given** no cell, or more than 16, **then** no picture is drawn.
6. **Given** the command line, **then** cells are named with commas between them.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Marking where the picture is at a larger scale than the chart was made for, and choosing cells
  by the scale of the picture: at a small scale, detail below its scale minimum is missing from a
  finer cell and the coarser cell's is not shown in its place. #1175.
- Choosing the cells of an area without being told their names, and tiles: #1176.
