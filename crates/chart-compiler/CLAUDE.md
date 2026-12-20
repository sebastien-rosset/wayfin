# chart-compiler

Turns S-57, S-101, S-63, BSB and MBTiles into the compiled chart store, and imports S-102,
S-104 and S-111 (ADR-0019) into the chart and environment stores.

- The only crate allowed to depend on GDAL, and through it on HDF5.
- Runs as a separate process: a bad file may crash it, never the engine.
- Reject unsupported product editions with a clear message; never guess.
- Input files are untrusted: no panics, fuzz the readers, bound memory use.
