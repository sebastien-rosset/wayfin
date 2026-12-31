# ADR-0049: Raster charts are read by our own code and tiled as lossless WebP

- **Date:** 2026-12-31
- **Decider:** product owner

## Context

Some producers publish charts only as pictures: BSB/KAP files and MBTiles (#714, #824, #825). ADR-0006
stores raster charts as WebP tile pyramids, but leaves the tile scheme open and names no code that
writes WebP. `docs/plan.md` had GDAL for reading KAP. A raster chart has no depths or objects, so it
is for drawing only and never feeds the route check or router.

## Options

To read BSB/KAP:

1. **Our own reader**, as for S-57. The format is a text header and run-length rows of palette
   numbers. It is external input we bound and fuzz ourselves.
2. **GDAL.** A large C dependency for one small format, and only `chart-compiler` could use it.

To write tiles:

1. **`image-webp`** (MIT or Apache-2.0, Rust only). Its encoder is lossless only, which suits charts:
   lines and lettering stay sharp.
2. **libwebp.** Smaller files, but C code behind `unsafe` bindings.
3. **PNG** through the `png` crate, already in the lock file. It departs from ADR-0006.

## Decision

Our own reader, in `chart-compiler`, written from the format and not from GPL or LGPL code. Tiles are
written by `image-webp`, which only `chart-compiler` may depend on.

The raster tile scheme:

- Web Mercator (EPSG:3857), tiles of 256 by 256 pixels, numbered z, x, y from the north-west.
- The finest level is the first whose pixels are no larger than the chart's. Coarser levels follow,
  down to the level where the chart is within one tile across.
- A pixel the chart does not cover is transparent. A tile with no covered pixel is not stored.
- Tiles are stored per chart in the chart store. Choosing between overlapping charts is done when
  they are read, not when they are compiled.
- A source that already holds tiles of this scheme (MBTiles) keeps its own picture bytes (PNG, JPEG
  or WebP) and is not encoded again.

Vector tiles stay open in ADR-0006.

## What was not checked

No published KAP chart was reachable from the build machine, so tile sizes and compile time are not
measured. The spec that uses this sets the limits and measures them on the first real chart.

## Consequences

- `tools/allowed-deps.txt` gets `image-webp` with the code that uses it. `deny.toml` checks it.
- The KAP reader and every parser of a raster file get fuzz targets (ADR-0023).
- GDAL is not needed for KAP. GeoTIFF is not decided here.

## Revisit when

Tiles of real charts are too large for a boat computer, or a source needs lossy pictures.
