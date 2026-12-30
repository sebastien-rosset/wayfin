# ADR-0046: GRIB2 is decoded by `grib`, behind the project's own framing check

- **Date:** 2026-12-30
- **Decider:** product owner

## Context

Forecasts arrive as GRIB2 files (ADR-0007, #978). They are external input: from a card, a download or a
reply over satellite. The fields that matter use different packings: complex packing with spatial
differencing (NOAA GFS), JPEG 2000 (GFS-Wave) and CCSDS (ECMWF open data).

## Options

1. **Write our own**, as with the chart reader. Every limit is ours, but it means complex packing and
   two decompressors (JPEG 2000, CCSDS) before the first field is read.
2. **The `grib` crate** (MIT or Apache-2.0). It can be built with decompressors in Rust only.
3. **ecCodes**, ECMWF's C library. Complete, but a large C dependency in the engine.

## Decision

Option 2.

- `grib` with default features off, and `jpeg2000-unpack-with-hayro`, `ccsds-unpack-with-rust-aec` and
  `png-unpack-with-png-crate`. Its default features link C libraries (`openjpeg-sys`, `libaec-sys`) and
  are not used.
- Only `ingest` depends on it, and none of its types appear in that crate's public interface.
- **The crate is not given unchecked input.** `ingest` first walks every message: each declared section
  length fits the bytes that are there, and each declared number of points is within a limit. What
  fails is refused.
- The decoder gets a fuzz target (ADR-0023).

## What was checked (2026-12-30, `grib` 0.21.2)

- One global 0.25° field each of GFS wind, GFS-Wave wave height and ECMWF wind: values and missing
  points agree with ecCodes to within 0.000002. 16 to 150 ms a field on a 4-core x86 machine.
- Without the framing check, randomly damaged copies of those files made the crate ask for up to 4 GB
  from one declared section length, which ended the process. It also panicked on a capacity overflow.
- With the check, 3000 damaged copies of each of the three files gave no panic and no allocation over
  256 MiB. This is a short test, not fuzzing.
- It reads GRIB2 only (GRIB1: #984). Lambert grids need its `proj` feature, a C library, which is not
  used (#982).

## Consequences

- `tools/allowed-deps.txt` gets `grib` with the code that uses it. `deny.toml` checks its dependencies.
- A defect in the crate that the framing check does not cover is a defect of the project: it is fixed
  upstream, or in a pinned fork as ADR-0041 does.

## Revisit when

Fuzzing finds panics or unbounded allocations that the framing check cannot stop and that are not fixed
upstream, or the crate stops being maintained. Then decode behind the same `ingest` interface with our
own code.
