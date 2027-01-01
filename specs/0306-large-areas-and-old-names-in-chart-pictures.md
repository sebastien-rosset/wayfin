# SPEC-0306: Large areas and old feature names in chart pictures

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0052
- **Issues:** part of #712

## User story

As a navigator zoomed in, I want an area's symbol and name to stay on the screen, and every mark
of a chart to have its symbol, so that I can tell what I am in.

## What this is

A symbol or text of an area was put in the middle of the whole area, which may be far outside the
picture. The rules ask for the middle of the visible part (`AreaPlacement:VisibleParts`).

Cells made before S-101 2.0, the IHO test cells among them, use feature names that the catalogue
has no rule for, so their features got the question mark. Where the current name is clear, the
rules are now given it; the chart store keeps the cell's own.

## Acceptance criteria

1. **Given** an area that reaches out of the picture, **then** its symbol and text are placed in
   the part that is seen, and none is drawn when no part is seen.
2. **Given** a feature named as before S-101 2.0 (buoys, beacons, restricted areas, the traffic
   separation zone, and a mooring facility by its category), **then** it is portrayed as the
   current type.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- A symbol or name part way along a line that is outside the picture: the rules give the place
  along the whole line.
