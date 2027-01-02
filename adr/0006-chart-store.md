# ADR-0006: Compiled chart store

- **Date:** 2026-12-20; vector tile scheme added 2027-01-02
- **Decider:** product owner
- **Amends:** ADR-0014 (how mariner settings reach the renderer)

## Decision

Charts are compiled once by `chart-compiler` into SQLite (3.54+, never below 3.53, WAL mode), in one
file for all cells. The store has the features that queries and checks read, and the display
tiles beside them. Vector tiles hold geometry only, as set out below; no mariner setting changes
them. Raster charts are stored as WebP tile pyramids (ADR-0049).

- **Cells.** Every cell is kept, including overlapping cells of different scales, with all the
  attributes of its features, so its coverage, data quality and depth contours are there too. A cell
  is added, replaced or removed whole, in one transaction.
- **Geometry** is WGS84 in integers of 1e-7 degrees (about 1 cm), which holds an ENC's positions
  exactly. Long lines and large areas are cut into pieces, each with its own box in an R*-tree. The
  shared nodes and edges of the source are not kept: a feature's pieces hold its positions.
- **Version.** The store states its schema version. It is never migrated: an engine or compiler that
  meets another version leaves the file as it is and says so, and the charts are compiled again from
  the source cells.
- **Code.** The store's schema, writing and reading are in `database` with the other SQLite stores
  (ADR-0032). `chart-compiler` may use that crate, as `engine` does.

The routing index (ADR-0020) is not stored: the `chart` crate builds it from these features for the
passage area when a route is solved, and hazard distances are computed from the features when a leg
is tested. Display quilting and routing source selection are independent.

## Vector tiles

### Why

A chart picture is drawn today from nothing each time. On a 4-core x86 build machine with no GPU,
one 1920-pixel-wide picture of a whole NOAA cell (US3WA1EF, 9,324 features drawn) took 1.3 s in
the portrayal rules, 0.2 s making shapes, 0.55 s making 40 million triangle corners and 2.1 s in
Mesa's software driver; US4WA1JI (5,757 features) took 0.8, 0.17, 0.48 and 1.9 s. A screen must
move a chart within 16.7 ms a frame (`goals/budgets.toml`), so what does not change with the view
must be made once and stay on the GPU.

### What a tile is

- Web Mercator (EPSG:3857), numbered z, x, y from the north-west, as the raster tiles of ADR-0049.
- Tiles are stored per cell. Choosing between overlapping cells is done when they are read.
- A place in a tile is a pair of 16-bit integers, 4096 units to the side of the tile, with a
  margin about it.
- The finest level of a cell is the first whose 256th of a tile side is no more than 0.3 mm at
  the cell's compilation scale. Coarser levels follow two apart, down to the level where the cell
  is within one tile across. A level is drawn from its own size up to four times that.
- A tile holds areas cut into triangles, each naming its feature; lines, each naming the edge of
  the cell that it is part of, with the distance along the edge (for dashes and symbols on lines);
  and points and soundings, each naming its feature. Area outlines are the edges, so a cut at the
  tile's side is never stroked, and a shared edge is held once.
- A level may move a line or an area's edge by no more than a quarter of a pixel at the largest
  size the level is drawn at. Edges are simplified one by one, so neighbouring areas keep meeting.
  No feature is dropped from any level.
- A tile holds no colour, symbol, text or drawing order.

### Portrayal beside the tiles

- The portrayal rules of the IHO catalogue run in `chart`, as now, and give each feature its
  drawing instructions. The renderer joins them to the tiles by feature. The rules are not written
  a second time in a shader.
- A setting that selects or recolours what the rules have already said is a shader input, and takes
  effect in the next frame with nothing run again: palette, display category, layers, scale minimum
  and dates.
- A setting that the rules read (safety contour and depth, shallow and deep contours, two or four
  shades, boundary and symbol style, and the like) runs the rules again for the cells on screen.
  The tiles stay. The old drawing stays on screen until the new instructions are ready.
- What depends on the view (which soundings would overlap, where the centred symbol of a partly
  seen area goes, where text goes) is decided in `chart` for the tiles on screen.

### Where the code is

- `chart` cuts features into tiles (pure geometry). `chart-compiler` writes them with `earcut`
  (MIT or Apache-2.0), which only `chart-compiler` may depend on. `database` holds them.
- A change to the scheme raises the store's version, and charts are compiled again.

### Options not taken

- **Colours and symbols baked into the tiles.** Simpler to draw, but every palette or depth
  setting would recompile the charts.
- **The rules rewritten as parameterised rules with a CPU and a shader evaluator** (ADR-0014 as it
  was). Every setting would restyle in one frame, but the IHO rules would be written twice more by
  us and kept in step with each new catalogue.
- **No triangles: the stencil fill the renderer has now.** No new dependency, but each area is two
  draws and a change of pipeline (13,500 steps in the picture of US3WA1EF), where triangles of one
  colour order draw together.

### What was not checked

No tile has been built: their size on disk and the compile time they add are not measured, and
neither is any time on a GPU or a Raspberry Pi. Rule time for only the depth features is not
measured. The spec that builds the tiles measures what it can.

## Revisit when

Rerunning the rules makes a depth setting feel slow on the reference hardware, or the tiles of
real charts are too large for a boat computer.
