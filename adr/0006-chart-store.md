# ADR-0006: Compiled chart store

- **Status:** Proposed
- **Date:** 2026-12-20

## Decision

Charts are compiled once by `chart-compiler` into SQLite (3.54+, never below 3.53, WAL mode):
vector tiles with geometry in quantised WGS84, all portrayal attributes kept, R*-tree indexes,
per-cell coverage and available depth contours; raster charts as WebP tile pyramids. Mariner
settings are applied at render time as shader inputs. ADR-0014 splits this: `chart` defines
each settings-dependent style rule and its CPU reference; `chart-render` evaluates it on the GPU.

## Open

Tile scheme, quantisation, schema versioning and migration. Record them here before the
steel thread loads its first cell.
