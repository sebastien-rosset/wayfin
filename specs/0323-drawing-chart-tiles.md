# SPEC-0323: Areas and lines of a compiled cell drawn from its tiles

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0012, ADR-0053
- **Issues:** #1176

## User story

As a navigator, I want the chart on the screen to move with my hand, so that panning and zooming
do not wait for the chart to be drawn again.

## What this is

The renderer takes the tiles of one cell (SPEC-0322) with the fills and lines that the portrayal
rules give its features, puts them on the graphics device once, and draws any view of them from
there. This is the first part of drawing from tiles: areas and plain lines.

## Acceptance criteria

1. **Given** a compiled cell and the catalogue, **then** its areas have the fill the rules give in
   the request's palette, and its edges the plain lines the rules give, without the masked edges
   and those on the limit of the data. What is not drawn this way is counted.
2. **Given** two drawings in one place, **then** the one of higher display priority lies over the
   other, and a line over a fill of its priority.
3. **Given** a view, **then** it is drawn from the coarsest level that is shown at no more than
   four times its size, or from the finest.
4. **Given** another view or other colours, **then** the geometry is not put on the device again.
5. **Given** a dashed line, **then** its gaps are left, by the distance along its edge.
6. **Given** a view with no width or height, or over the largest picture, **then** it is an error.
7. **Given** `chart draw --tiles`, **then** the picture is drawn this way, and `--frames N` also
   reports the times of N frames of a moving view.

## Budgets

`render.frame_time_p99_ms_pi5` (16.7 ms) and `render.target_fps_desktop` (120). Measured on the
build machine's software driver, which is neither; the figures are in the pull request.

## Out of scope

- Symbols (SPEC-0350), patterns, line styles of the catalogue, texts, light sectors, current arrows, more than
  one cell, and scale minimum. The display category and hidden layers of a request are applied when
  the mesh is built, not as shader inputs: #1341.
- Depth settings that rerun the rules are a new mesh, not an update of one.
