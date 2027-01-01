# S-104 and S-111 test files (SPEC-0260)

Made by `make.py`, with what libhdf5 reads in each (`*.expected`: time, row, column, then speed and
direction, or height). `refused-*.h5` (`refused-bomb.h5` holds a chunk that inflates to 64 MiB,
`refused-nested-type.h5` a record type nested 60 deep), `not-finite.h5`, `own-datum.h5` and `wide-*.h5`, `narrow-big.h5`, `unnamed.h5` are copies with one thing changed.

| Files | Source | Terms |
| --- | --- | --- |
| `s111-1.0-noaa.h5` | NOAA S-111, SFBOFS, run 2026-12-30 03 UTC, cut to 12 by 16 points at the Golden Gate and 3 times | US government work, public domain |
| `s104-2.0-noaa.h5` | NOAA S-104 sample, Charleston, run 2025-12-17 12 UTC, cut the same way | US government work, public domain |
| `s111-2.0-s100py.h5` | made-up values written by NOAA's `s100py` 2.0.1 as S-111 2.0 | written for this project |
| `crash-layout-overflow.h5` | found by fuzzing: sizes that overflow | written for this project |
