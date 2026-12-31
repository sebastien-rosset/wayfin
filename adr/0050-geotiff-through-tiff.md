# ADR-0050: GeoTIFF is read through the `tiff` crate, placed by our own code

- **Date:** 2026-12-31
- **Decider:** product owner

## Context

Satellite pictures and scanned charts are also published as GeoTIFF (#825): a TIFF picture with tags
saying where it is. The picture can be compressed in several ways, and its position can be given in
thousands of coordinate systems. It is external input. It is drawn only (ADR-0049).

## Options

1. **The [`tiff`](https://crates.io/crates/tiff) crate** (MIT, Rust only, of the `image-rs` project,
   as `image-webp` is) for the picture, and our own code for the position tags of a few coordinate
   systems.
2. **GDAL.** Every compression and coordinate system, but a large C dependency, and PROJ with it.
3. **Our own TIFF reader.** Strips, tiles and each decompressor are much code for a solved problem.

## Decision

Option 1. Only `chart-compiler` depends on `tiff`, with its `deflate`, `lzw` and `jpeg` features.

The position is read from the GeoTIFF tags by our code, for these systems only: WGS84 latitude and
longitude, Web Mercator, and the UTM zones on WGS84. NAD83 is taken as WGS84, since the two differ by
about a metre or two. A file in any other system is refused, and says which. No PROJ.

## Consequences

- `tools/allowed-deps.txt` gets `tiff` with the code that uses it. `deny.toml` checks its
  dependencies.
- The reading of a GeoTIFF gets a fuzz target (ADR-0023).
- A producer that publishes in another system needs that system written and tested first.

## Revisit when

A source crews need uses a system that is costly to write ourselves, or fuzzing finds failures in the
crate that are not fixed upstream.
