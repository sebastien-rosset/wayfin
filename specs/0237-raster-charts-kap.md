# SPEC-0237: Adding a BSB/KAP raster chart and reading its tiles

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0023, ADR-0049
- **Issues:** #824 (tracker #715)

## User story

As a cruiser in waters whose charts are published only as pictures, I want to add a KAP chart, so
that a screen can draw it where it belongs.

## What this is

A client of `engine-api` adds one `.KAP` file, lists the raster charts, reads their tiles and removes
them. `chart-compiler` reads the file and writes the tiles of ADR-0049, as its own process. A raster
chart has no depths or objects: nothing that checks or plans a route reads it.

## The file

A text header of `TAG/value` records, ended by the bytes `0x1A 0x00`, then one byte with the number of
bits of a palette number (1 to 7), then a row for each line of the picture: the row's number, runs of
one palette number, and a zero byte. A table of row offsets may end the file.

The layout follows GDAL's `frmts/bsb/bsb_read.c` (MIT), as a reference. No GPL or LGPL reader is read
or copied.

| Record | Use |
| --- | --- |
| `BSB/` or `NOS/` | `NA` name, `NU` number, `RA` width and height |
| `KNP/` | `SC` scale, `GD` horizontal datum, `PR` projection |
| `RGB/n,r,g,b` | the day palette |
| `REF/n,x,y,lat,lon` | a pixel and the position it is at |
| `PLY/n,lat,lon` | the corners of the charted area, without the margin |
| `DTM/dlat,dlon` | seconds added to a chart position to give WGS84 |

**Georeferencing** is fitted to the `REF` points by least squares, from Web Mercator coordinates to
pixels: a plane (affine) fit for a Mercator chart, a second order fit otherwise. The header's own
polynomials (`WPX` and the like) are not used.

## Operations

| Operation | Does |
| --- | --- |
| `add_raster(file, stop)` (`ChartChange`) | compiles the file into the store, replacing the chart of the same number; answers what it added |
| `rasters()` (`ChartRead`) | each stored raster chart: number, name, scale, bounds, finest and coarsest level; in the order of numbers |
| `raster_tile(number, z, x, y)` (`ChartRead`) | the WebP bytes of that tile, or none |
| `remove_raster(number)` (`ChartChange`) | removes it; says whether there was one |

## Limits

A file of at most 512 MB, a picture of at most 40,000 pixels a side and 400 million pixels in all, a
header of at most 1 MB. The largest charts NOAA published were about 20,000 by 15,000 pixels, so the
limits are well above them and keep the decoded picture under 400 MB.

## Acceptance criteria

1. **Given** a well-formed file, **then** its header records and every pixel are read; runs longer
   than one byte included.
2. **Given** a row that ends short, **then** the rest of it is transparent; **given** a run past the
   end of a row, **then** it is cut at the end.
3. **Given** a file that is not a KAP chart, is cut short in its header or rows, or is over a limit,
   **then** it is refused with why, and no bytes make the reader panic.
4. **Given** a chart with no name or number, no size, no palette, fewer than three `REF` points (six
   for a chart that is not Mercator), `REF` points that do not fix the fit, or a datum other than
   WGS84 without `DTM`, **then** it is refused with why.
5. **Given** `REF` points of a Mercator chart, **then** a position maps to its pixel within one pixel,
   with the `DTM` shift applied.
6. **Given** a compiled chart, **then** each finest tile shows the chart's pixel at each tile pixel's
   position, and is transparent outside the picture and outside the `PLY` outline.
7. **Given** the finest level, **then** each coarser level is made from the one below, down to the
   level where the chart is within one tile across; no tile without a covered pixel is stored.
8. **Given** a compiled chart, **then** `rasters` gives it and `raster_tile` its tiles; **given** a
   tile outside it, **then** none.
9. **Given** a chart of a stored number, **when** added, **then** it replaces that one whole; **given**
   a file that is refused, **then** the store is as before.
10. **Given** a stored number, **when** removed, **then** it and its tiles are gone and
    `remove_raster` says so; **given** another, that there was none.
11. **Given** a stop, **then** the compiler is ended, `add_raster` fails as cancelled and the store is
    as before.
12. **Given** any raster chart in the store, **then** a route check and a route are as without it.
13. **Given** an obfuscated `.NOS` or `.NO1` file, which has 9 added to every byte, **then** it is read as
    the chart it hides, whatever its name.
14. **Given** a chart across the 180° meridian, **then** it has its tiles at both edges of the world and
    its bounds have the west edge above the east one. Reference points that span more than half the world
    are refused.

## Design

No UI; drawing raster charts is a UI issue. New dependency `image-webp` (ADR-0049).

## Budgets

None in `goals/budgets.toml`. A synthetic chart of 10,000 by 10,000 pixels compiles in 3 s with a
peak of 113 MB into 10 MB of tiles (4-core x86 machine). A scanned chart compresses less.

## Out of scope

- MBTiles and GeoTIFF: #825.
- The dusk and night palettes: #1081. Checking against published charts: #1083.
- Quilting of overlapping charts, and drawing: #712 and UI issues.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Separate operations for raster charts**, not `add_set`. A raster chart is one file with no
   edition or updates, and nothing about it is a cell.
2. **The fit uses the `REF` points, not the header's polynomials.** Their term order is not written
   down anywhere we may rely on; a fit of the points can be tested. Cost if wrong: a chart whose
   points are poor is drawn a few pixels off.
3. **A chart on another datum without `DTM` is refused** rather than drawn where it may be hundreds of
   metres off.
