# SPEC-0360: The time zone map of a turned view

- **Charter job:** Plan, Navigate
- **Owner:** Sebastien Rosset
- **Decision records:** ADR-0037, ADR-0038

## User story

As a sailor with the chart turned course up, I want the clocks labelled where I can see them, so
that I do not have to turn the chart back to read them.

## Acceptance criteria

1. A client can ask for the zone map of a turned rectangle, given by its four corners in order, and
   an instant. The rectangle is the one seen on a Mercator map: its sides are straight there, and
   each spans less than half the way round the world.
2. Every label is inside the rectangle.
3. Every offset seen in the rectangle, on land or at sea, has at least one label there, however
   small its part, down to the spacing of the places looked at (a twenty-fourth of the box across,
   a sixteenth down); an offset seen only in the corners of the box has none.
4. The boundary lines, the nautical zones and the credit are those of the box around the rectangle
   (SPEC-0317, criteria 1, 2 and 4), across the 180° meridian too.
5. Corners that are not a convex rectangle or other convex four-sided shape are refused.

## Out of scope

- The head asking for the turned map: a screen matter, issue to follow.
