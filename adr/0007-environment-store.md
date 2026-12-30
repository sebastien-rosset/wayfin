# ADR-0007: Environment store and time model

- **Date:** 2026-12-20

## Decision

- Two clocks: *now* drives navigation and alarms; *view time* drives display. Alarms always run on now.
- Datasets declare a time domain: discrete steps, continuous function, cyclic, recorded series, events.
- One interface: `sample(dataset, place, time)` returns value, units, a quality flag and
  provenance (see Additions).
- Gridded data (GRIB, NetCDF, S-104, S-111) decoded once into area x time x parameter chunks in
  SQLite, sized to upload as GPU texture slices. Wind and currents interpolate as vectors.
- A value is stored as a **16-bit integer with a scale and an offset per chunk**, in SI units. One
  code means missing. A stored value differs from the decoded one by at most one scale step, which
  is at most 1/65,534 of the chunk's range. A GPU path converts to floats when it uploads.


## Additions (2026-12-20)

- Every dataset is identified by **source, model, run time and ensemble member**, never by file.
  Several runs and members coexist, so the router and the display can compare them (#2).
- **Layered sources.** A query for a parameter at a place and time is answered from a ranked
  stack of datasets (for example a regional model over a global one), blending across area and
  time boundaries. Every sampled value carries its **provenance**: the contributing datasets and
  their weights (one dataset with weight 1 away from boundaries), so the display and the router
  can say which model applies where (#10).
- **Point observations** (buoys, ships, shore stations) are stored as time series at a location
  alongside gridded data, so forecasts can be checked against observations (#11). Each
  observation keeps its observation time separate from its receive time, and its age is always
  shown; an observation is never presented as live.
- Network sources (downloads, observation feeds) are optional for navigation: everything they
  provide is cached, and the engine navigates without them (offline-first).
- **Sea state** (significant height, period, direction, for wind waves and swell) is a
  first-class parameter set, used by routing limits and corrections (#5, ADR-0015).
- Time-stamped imagery (satellite, radar) is a raster layer with a time domain.

## Why not 16-bit floats (2026-12-30)

The first text of this record stored 16-bit floats. They end at 65,504, so sea-level pressure in
pascals (about 101,325) does not fit, and a temperature near 288 K is kept in steps of 0.25 K. Keeping
floats with a unit and an offset per parameter also works, but its precision varies across the range,
which scaled integers do not.

## Open

Chunk layout, blending method at boundaries, and the supported models list.
