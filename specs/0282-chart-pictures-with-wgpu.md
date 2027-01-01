# SPEC-0282: Chart pictures drawn with wgpu

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0053, ADR-0014
- **Issues:** part of #712

## User story

As a developer of the chart display, I want one renderer to draw chart pictures and the screen, so
that what is drawn is built once.

## What this is

The engine says what a picture holds as drawing data: its size, its background and its shapes, in
order, in pixels from the north-west corner. A shape is a fill (rings, a colour and how much of it
covers) or the segments of a stroke (a width and a colour; dashes are already cut). `chart-render`
draws that data with wgpu into a picture and writes it as PNG. `chart draw` uses it. The
rasteriser of SPEC-0270 leaves the product.

## Acceptance criteria

1. **Given** drawing data, **then** the picture has its size and background.
2. **Given** a fill, **then** the places inside an odd number of its rings take its colour, mixed by
   its cover, and the others do not.
3. **Given** two fills that share an edge, **then** no line of the background shows between them.
4. **Given** the segments of a stroke, **then** they are drawn at their width, with round ends.
5. **Given** later shapes, **then** they lie over earlier ones.
6. **Given** a machine without a graphics adapter, **then** there is no picture, and why is said.
7. **Given** a size of nothing or over 4096 pixels, **then** there is no picture.
8. **Given** any drawing data, numbers that are not finite among it, **then** nothing panics.
9. **Given** `chart draw`, **then** the file written is the picture of `chart-render`.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Text: SPEC-0289. Area patterns: SPEC-0284.
- Drawing into a screen's surface: a head (#712).
