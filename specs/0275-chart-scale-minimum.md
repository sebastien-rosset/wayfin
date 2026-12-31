# SPEC-0275: Scale minima in a chart picture

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0011, ADR-0052
- **Issues:** part of #712

## User story

As a developer of the chart display, I want the picture of a cell (SPEC-0270) to leave out detail
that the producer says is not meant for so small a scale, so that a picture of a large area can be
read.

## What this is

A producer gives a feature the smallest scale at which it is meant to be read, and the rules pass
it on with the drawing instructions. The picture's scale is that of its middle latitude, at 96
pixels an inch. A buoy, beacon, light or other mark, and a rock, wreck or obstruction, is drawn at
every scale: navigation aids are never decluttered.

## Acceptance criteria

1. **Given** a picture at a smaller scale than a feature's scale minimum, **then** the feature is
   not drawn, and the features left out so are counted.
2. **Given** a picture at the scale minimum or larger, or a feature without one, **then** it is
   drawn.
3. **Given** a mark or a danger, **then** it is drawn whatever its scale minimum.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Scale maxima, and keeping symbols apart from one another: for the display.
