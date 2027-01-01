# ADR-0019: Importing S-102, S-104 and S-111 (HDF5)

- **Date:** 2026-12-31 (first decided 2026-12-20)
- **Decider:** product owner
- **Open:** how much more the files are checked before and around the reader (#1197).

## Context

S-102 (bathymetric surface), S-104 (water levels) and S-111 (surface currents) are HDF5 files
following IHO product profiles. They feed two places:

- S-102 feeds the coastal-routing depth model and the route check, like chart depth data. It
  changes rarely.
- S-104 and S-111 are forecasts that update several times a day. They go into the environment
  store (ADR-0007) as time-varying grids, and they need importing on the boat, offline, from
  downloaded or side-loaded files.

HDF5 is complex, and the reference library is C. Input files are untrusted. The engine runtime
must stay small, pure where possible (ADR-0014), and must not crash on a malformed file.

The files that are published are not all of the current editions (S-111 2.0.0, S-104 2.0.0): on
2026-12-31 NOAA's S-111 forecasts were edition 1.0, and its only S-104 files were a 2.0 sample for
Charleston.

## Options

1. **GDAL drivers in a separate process.** Maintained with the IHO profiles in mind, but a large C
   and C++ dependency to build and ship, hard on iOS and Android. Its S-111 driver reads regular
   grids only.
2. **A pure-Rust HDF5 reader, with our own library for the S-100 profiles.** No C, and it builds
   wherever the engine does. The crates are young, and the profile layer (grids, time series, data
   coding formats, metadata) is ours to write and keep right.
3. **libhdf5 bindings.** A large C library. Rejected.

## Decision

Option 2.

- HDF5 is read by the [`hdf5-pure`](https://crates.io/crates/hdf5-pure) crate (MIT or
  Apache-2.0), used for reading only, with deflate as its one optional part.
- The S-100 profiles are read by a library crate of the project's own, a core crate (ADR-0014). It
  takes the bytes of a file and returns grids in SI units with their times, datum and provenance.
  No type of `hdf5-pure` appears in its interface, and nothing else depends on `hdf5-pure`.
- The engine runs the import in its own process, as it does for GRIB2, not in a separate program
  (2027-01-01). A panic of the reader refuses the file. An abort, or an allocation the limits miss,
  would end the program that is importing. The library does not assume where it runs, so moving the
  import out later is a small change.
- The library checks a dataset's record size, shape and chunk size against its limits before reading
  it. The library gets a fuzz target (ADR-0023).
- Editions and data coding formats that are read are listed by the library and checked. Anything
  else is refused with a clear message, never guessed.
- GDAL and libhdf5 are not used for these files.

## What was checked (2026-12-31, `hdf5-pure` 0.49.0)

- Two NOAA S-111 files of San Francisco Bay (edition 1.0) and one NOAA S-104 sample (edition 2.0):
  the bytes of every values dataset are the same as libhdf5 reads. The library read the whole of one
  S-111 file in 0.14 s and the S-104 sample in 0.07 s on an x86 machine. Not measured on a Pi 5.
- Fuzzing: 360,000 runs on the crate alone and 650,000 on the library, about 7 minutes each, found
  nothing. This is short.
- It builds for `wasm32-unknown-unknown`.
- [`hdf5-reader`](https://crates.io/crates/hdf5-reader) 0.13.1 was chosen first and dropped: fuzzing
  found a file that overflows a multiplication in it.

## Consequences

- `tools/allowed-deps.txt` gets `hdf5-pure` with the code that uses it. `deny.toml` checks its
  dependencies.
- Devices without the chart compiler are no longer barred from importing forecasts.
- A defect in the crate is a defect of the project: it is fixed upstream, or in a pinned fork as
  ADR-0041 does.
- Importer tests use public NOAA data and IHO samples.
- Imported values keep provenance (ADR-0007): producer, dataset, issue time and, for S-104 and
  S-111, the forecast time of each grid.

## Revisit when

Fuzzing finds panics or unbounded allocations that are not fixed upstream and that no check or
separate process can contain, the crate stops being maintained, or files that boats need use parts
of HDF5 it cannot read.
