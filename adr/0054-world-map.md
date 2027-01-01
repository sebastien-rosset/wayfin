# ADR-0054: A coarse world map from OpenStreetMap and Natural Earth, outside the chart store

- **Date:** 2027-01-01
- **Decider:** product owner

## Context

Before any chart is installed there is nothing to choose a chart area on. A coarse map of the world
is needed at first start, offline, small enough to come with the program, and replaceable by download.

## Options

Coastline data, measured as differences of positions to about 11 m, compressed:

1. **OpenStreetMap simplified land polygons** (4.5 MB). Current, rebuilt daily. ODbL: credit, and a
   derived database is offered under ODbL. Lakes are drawn as land.
2. **GSHHG, high resolution** (5 MB with lakes). LGPL-3, last released in 2017.
3. **Natural Earth 10 m** (1.3 MB). Public domain, too coarse to recognise Puget Sound.
4. **A raster tile map.** It cannot be recoloured for night.

## Decision

- Land from option 1, large lakes and place names from Natural Earth (public domain).
- A build script makes one file of three levels of detail, cut into tiles, about 8 MB. It is not
  compiled into the program: it lies beside it, and a newer one is a download job (ADR-0051) from a
  release of the repository.
- It is not a chart. It is not in the chart store, and the route check and router never read it. A
  client draws charts over it wherever they have coverage, and gives its credit.

## Consequences

- The file is a database derived from OpenStreetMap: it is published under ODbL 1.0 with its
  credit, and the script that makes it is public.
- Lakes that Natural Earth does not have, Lake Washington among them, show as land.
- The repository publishes a release asset, rebuilt monthly by a workflow.
- Packaging a release of the program must put the file beside it.

## Revisit when

The missing lakes matter to users, or a screen needs more than coast, lakes and names.
