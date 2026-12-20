# ADR-0007: Environment store and time model

- **Status:** Proposed
- **Date:** 2026-12-20

## Decision

- Two clocks: *now* drives navigation and alarms; *view time* drives display. Alarms always run on now.
- Datasets declare a time domain: discrete steps, continuous function, cyclic, recorded series, events.
- One interface: `sample(dataset, place, time)` returns value, units and a quality flag.
- Gridded data (GRIB, NetCDF, S-104, S-111) decoded once into area x time x parameter chunks,
  16-bit floats in SQLite, sized to upload as GPU texture slices. Wind and currents interpolate
  as vectors.

## Open

Chunk layout and supported models list.
