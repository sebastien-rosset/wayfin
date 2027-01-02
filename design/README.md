# Design

The design system (tokens, type, colour for day, dusk and night, touch sizes, components) and the
design frames for each spec are owned by the designer. This folder holds exported tokens and
links to the source files in the design tool.

Rules:

- Every screen is designed in all its states before it is built.
- Visual regression baselines are approved by the designer, never by Claude.
- Night mode applies to the whole UI, not just the chart.

## Icons and buttons

They are all in `crates/head/src/controls.slint`. A screen takes them from there and adds none of
its own.

- An icon is a line drawing on a 24 by 24 grid, with one 2 pixel stroke and round ends.
- A button is at least 44 pixels each way, with 12 pixel corners, a soft fill and no border. One
  that is on is dark.
- Buttons that belong together share one fill (earlier and later; longer and shorter span).
- Every button with an icon has a name that a screen reader says.
- A word stays a word where no picture says it better (*Now*).
