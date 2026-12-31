# SPEC-0239: Adding an MBTiles raster map and reading its tiles

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0023, ADR-0032, ADR-0049
- **Issues:** #825 (tracker #715). Builds on SPEC-0237.

## User story

As a cruiser, I want to add a file of satellite pictures or scanned charts, so that a screen can draw
them where the charts show too little.

## What this is

`add_raster` of SPEC-0237 also takes an [MBTiles 1.3](https://github.com/mapbox/mbtiles-spec/blob/master/1.3/spec.md)
file, told by its first bytes, not its name. Its tiles are Web Mercator tiles already, so they are
kept as they are (ADR-0049). Listing, reading and removing are those of SPEC-0237.

| Stored | From |
| --- | --- |
| number | the file's name without its ending |
| name | `name` of `metadata`, else the number |
| bounds | `bounds` of `metadata` (west, south, east, north), else what the finest tiles cover |
| zoom levels | the lowest and highest of the tiles, whatever `metadata` says |
| tiles | each row of `tiles`, its `tile_row` counted from the south turned to count from the north |

A tile's picture is PNG, JPEG or WebP, so `raster_tile` gives any of the three.

## Limits

At most 2,000,000 tiles of at most 4 MB each, zoom 0 to 22. The count is that of a region of about
150 by 150 km to zoom 18 with its coarser levels.

## Acceptance criteria

1. **Given** an MBTiles file, **when** added, **then** it is listed with the name, bounds and zoom
   levels above, and each tile reads back byte for byte at its z, x, y from the north-west.
2. **Given** no `bounds`, or bounds that are not a part of the world, **then** they are what the
   finest tiles cover; **given** no `name`, **then** the number is the name.
3. **Given** a file that is damaged, has no `tiles`, no tile, a tile that is not PNG, JPEG or WebP
   (vector tiles), a tile outside its zoom, or is over a limit, **then** it is refused with why and
   the store is as before.
4. **Given** any bytes, **then** reading them does not panic.

Not implemented: #825

## Design

No UI; drawing is a UI issue. No new dependency: SQLite is already used.

## Budgets

None in `goals/budgets.toml`.

## Out of scope

- GeoTIFF: it stays in #825 and needs a decision on a decoder.
- `grids` and UTFGrid data of MBTiles: not read; they carry no picture.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The number is the file's name**, since MBTiles has no identifier. Adding a file of the same name
   replaces the map. Alternative: the `name` in `metadata`, which many tools leave as a default.
2. **Tiles are copied into the chart store** rather than read from the file where it lies. Alternative:
   keep a path to it, which saves disk but breaks when the file moves or its card is taken out.
