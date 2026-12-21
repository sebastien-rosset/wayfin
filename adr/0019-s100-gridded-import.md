# ADR-0019: Importing S-102, S-104 and S-111 (HDF5)

- **Status:** Accepted
- **Date:** 2026-12-20
- **Decider:** product owner

## Context

S-102 (bathymetric surface), S-104 (water levels) and S-111 (surface currents) are HDF5 files
following IHO product profiles. Current editions: S-102 3.0.0, S-104 2.0.0, S-111 2.0.0. They
feed two places:

- S-102 feeds the coastal-routing depth model and the route check, like chart depth data. It
  changes rarely.
- S-104 and S-111 are forecasts that update several times a day. They go into the environment
  store (ADR-0007) as time-varying grids, and they need importing on the boat, offline, from
  downloaded or side-loaded files.

HDF5 is complex, and the reference library is C. Input files are untrusted. The engine runtime
must stay small, pure where possible (ADR-0014), and must not crash on a malformed file.

## Options

1. **GDAL drivers in a separate import process.** GDAL has S102 (since 3.8), S104 and S111
   (since 3.9) drivers, updated to read S-102 3.0 and S-104 and S-111 2.0, built on libhdf5.
   Mature and maintained with the IHO profiles in mind. Reuses the existing rule that only the
   compiler uses GDAL. Heavy to ship on iOS and Android.
2. **A pure-Rust HDF5 reader in the engine.** Crates exist (for example `hdf5-pure`,
   `hdf5-reader`, `rust-hdf5`), compile everywhere including wasm32, and need no C. They are
   young; we would also write the S-100 profile layer ourselves (grids, time series, data
   coding formats, metadata).
3. **libhdf5 bindings in the engine.** Brings a large C library into the runtime. Rejected.

## Decision

- **Now: option 1.** S-102, S-104 and S-111 are imported by the compiler process (today
  `chart-compiler`, which becomes the import tool for compiled data in general). It writes
  depth tiles into the compiled chart store and environment chunks into the environment store.
  libhdf5 is reached only through GDAL in that process; no other crate depends on HDF5.
- The import runs as a **separate, low-privilege process**. A malformed file can crash it but
  never the engine; the engine reports the failed import.
- On devices that do not ship the importer (iOS, Android, the web head), compiled data comes
  from another engine on the boat network (ADR-0009 offload) or from a prebuilt pack.
- **Spike before beta 1:** evaluate pure-Rust readers (option 2) against NOAA's published S-102,
  S-104 and S-111 data and the IHO sample data, for correctness, speed on a Pi 5 and
  maintenance. If one passes, a new decision record moves S-104 and S-111 import into the engine
  so phones and tablets can import forecasts themselves.
- Supported editions are listed by the importer and checked on import. An unsupported edition is
  rejected with a clear message, never guessed.

## Consequences

- No new runtime dependency. GDAL must be built with HDF5 for the compiler.
- Importer tests use public NOAA data and IHO samples. The S-100 profile mapping is fuzzed.
- Imported values keep provenance (ADR-0007): producer, dataset, issue time and, for S-104 and
  S-111, the forecast time of each grid.

## Revisit when

The spike finds a pure-Rust reader that passes, or importing forecasts on phones and tablets
becomes required before an on-board engine is common.
