# SPEC-0353: Scale minimum of a compiled cell drawn from its tiles

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006
- **Issues:** #1341

## User story

As a navigator, I want minor detail to leave the chart as I zoom out, so that I can read what
matters.

## What this is

The portrayal rules give some features the smallest scale at which they are meant to be read. A
picture leaves them out at smaller scales; so does drawing from tiles, as the view changes and
without the geometry being sent again.

## Acceptance criteria

1. **Given** a view at a smaller scale than a feature's scale minimum, **then** nothing of the
   feature is drawn; at that scale or a larger one it is.
2. **Given** a mark or a danger, **then** it is drawn at every scale, as in a picture.

## Out of scope

- The scale of a view is that at the middle latitude of the cell, not of the view: #1368.
