# s100-grid

Reads S-104 and S-111 HDF5 files into grids (SPEC-0260, ADR-0019).

- All input is untrusted: return errors, never panic. The fuzz target is `fuzz/`.
- The only crate that depends on `hdf5-reader`; none of its types in the public interface.
- A core crate (ADR-0014): bytes in, values out. No files, threads or network of its own.
- Test files and their expected values are made by `tests/data/make.py` from libhdf5.
