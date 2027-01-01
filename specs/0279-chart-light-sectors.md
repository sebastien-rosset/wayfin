# SPEC-0279: Light sectors in a chart picture

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0052
- **Issues:** part of #712

## User story

As a developer of the chart display, I want the picture of a chart (SPEC-0270) to show the sectors
of lights, so that the crew can see from where which colour is seen.

## What this is

The S-101 rules draw a sectored light as two legs and an arc in the colour of the sector, and a
major light without sectors as a ring. They are drawing instructions of lines that are not part of
the chart: `AugmentedRay` (a line from the point of the feature, by bearing and length) and
`ArcByRadius` with `AugmentedPath` (arcs about it). The picture draws them. Their length or radius
is in millimetres on the picture, and a leg may instead be as long as on the ground. Bearings are
clockwise from north.

They belong to the viewing group of lights, so the `lights` layer (SPEC-0278) leaves them out
with the flares. The `light-sectors` layer leaves out the legs, arcs and rings of lights and keeps
the flares.

## Acceptance criteria

1. **Given** a ray, **then** it is stroked from the point of the feature at its bearing, as long as
   its length in millimetres, or in metres on the ground.
2. **Given** arcs of an augmented path, **then** each is stroked at its radius about the point, from
   its start bearing clockwise for its angle, in every line style asked for, in that order.
3. **Given** a line instruction after the geometry is cleared, **then** it is drawn on the feature
   again.
4. **Given** a ray or an arc whose numbers or units cannot be read, **then** it is not drawn and is
   counted.
5. **Given** the lights or the light-sectors layer is hidden, **then** no leg or arc is drawn;
   light-sectors leaves the flares.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- The words of a light: #1192.
- Legs drawn to their full range on request (the rules' `FullLightLines`).
