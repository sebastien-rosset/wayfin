# SPEC-0296: Approximate positions in chart pictures

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0052
- **Issues:** part of #712

## User story

As a navigator, I want a coastline, a depth contour or a danger whose position is doubtful to look
doubtful, so that I give it more room.

## What this is

A chart says how good a position is (`QUAPOS`, `qualityOfHorizontalMeasurement`), on points and on
each edge of a line or an area. The store keeps it (SPEC-0187), but the rules were never told, so
every position was drawn as surveyed. The rules ask for it as a `SpatialQuality` information type
of the spatial object, and draw an approximate line broken and put a low accuracy symbol on an
approximate point.

## Acceptance criteria

1. **Given** a stored cell whose edges say how good their positions are, **then** the edges read
   back with it.
2. **Given** a coastline, land or depth contour along an edge whose position is approximate,
   **then** the rules draw that edge as a low accuracy line and the other edges as before.
3. **Given** a point or sounding feature whose position is approximate, **then** the rules add
   their low accuracy symbol or style.
4. **Given** a position that is surveyed, or of no stated quality, **then** the picture is as
   before.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- The accuracy in metres (`POSACC`): the rules do not draw it.
