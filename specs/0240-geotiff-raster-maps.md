# SPEC-0240: Adding a GeoTIFF raster map and reading its tiles

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0023, ADR-0049, ADR-0050
- **Issues:** #825 (tracker #715). Builds on SPEC-0237.

## User story

As a cruiser, I want to add a satellite picture or scanned chart published as GeoTIFF, so that a
screen can draw it where it belongs.

## What this is

`add_raster` of SPEC-0237 also takes a GeoTIFF file, told by its first bytes. Its picture is tiled as a
KAP chart's is (ADR-0049). Its number is the file's name without its ending, and its name is the same.

## The file

| Read | Supported |
| --- | --- |
| picture | 8 bits a sample: grey, palette, RGB, or RGB with alpha; deflate, LZW, JPEG or none |
| position | `ModelTiepoint` with `ModelPixelScale`, or `ModelTransformation` |
| system | WGS84 latitude and longitude (4326), Web Mercator (3857), UTM on WGS84 (32601 to 32660, 32701 to 32760); NAD83 as WGS84 (4269, 26901 to 26923) |
| no data | a pixel of alpha 0, or of the `GDAL_NODATA` value, is not covered |

## Limits

Those of SPEC-0237: a file of at most 512 MB, at most 40,000 pixels a side and 400 million in all.

## Acceptance criteria

1. **Given** a GeoTIFF of each supported picture, **then** each finest tile shows the file's pixel at
   each tile pixel's position; pixels of no data are transparent.
2. **Given** each supported system, **then** a position maps to its pixel within one pixel.
3. **Given** a position in UTM, **then** it is within 0.01 m of published test values.
4. **Given** a file without a position, in another system, with another kind of sample, damaged or over
   a limit, **then** it is refused with why and the store is as before.
5. **Given** any bytes, **then** reading them does not panic.
6. **Given** a palette picture in a BigTIFF file, **then** it is read as in a classic one.
7. **Given** a picture stored plane by plane, **then** it is read as one stored pixel by pixel.

## Design

No UI. New dependency `tiff` (ADR-0050).

## Budgets

None in `goals/budgets.toml`. A UTM picture of 10,000 by 10,000 pixels (LZW, RGB, 5 m a pixel)
compiles in 7 s with a peak of 364 MB into 34 MB of tiles (4-core x86-64 cloud machine, release
build). The worst the limits allow, 400 million pixels with alpha, needs a 1.6 GB buffer for the
picture; the compiler is a process of its own, so running out of memory fails the addition only.
Positions are interpolated over blocks of 16 tile pixels where that is within a tenth of a
picture pixel; projecting every pixel took 72 s.

## Out of scope

Each is refused with why.

- Other coordinate systems, such as national grids: each needs its own projection and datum shift
  written and tested, without PROJ. One is added when a chart that a crew has needs it.
- Pictures of 16 bits or floating point: elevation data is not a map picture, and a 16-bit picture
  needs a stretch chosen for each file.
- Samples after the colour that are not alpha, and `YCbCr` that is not in JPEG or is stored plane
  by plane: no file met so far has them.
- A map across the 180° meridian, which KAP does not do either: #1082.

More than the first picture of a file (overviews) is not read: the pyramid is made from the first.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Three kinds of system only.** They cover web imagery and UTM-based scans without PROJ. A file in a
   national grid is refused until that grid is written.
2. **NAD83 is taken as WGS84.** The error is a metre or two, below a satellite picture's own accuracy.
