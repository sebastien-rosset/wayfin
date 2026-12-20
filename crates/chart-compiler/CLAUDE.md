# chart-compiler

Turns S-57, S-101, S-63, BSB and MBTiles into the compiled chart store.

- The only crate allowed to depend on GDAL.
- Input files are untrusted: no panics, fuzz the readers, bound memory use.
