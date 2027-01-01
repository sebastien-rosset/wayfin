# SPEC-0288: GRIB edition 1

- **Charter job:** Plan
- **Owner:** product owner
- **Decision records:** ADR-0046
- **Issues:** #984

## User story

As a navigator, I want the forecast files Saildocs sends me to open, because they are GRIB edition 1.

## What this is

Edition 1 messages are read as edition 2 messages are (SPEC-0219), for what marine forecast files by
email hold: a regular latitude and longitude grid with simple packing, with or without a bitmap, and
from parameter tables 1 to 3 the pressure at sea level, wind at 10 m, gusts, significant wave height,
and primary wave direction and period. Fields at a time, and analyses, are read; accumulations and
averages are not. Anything else is counted as not read. A message of 8 MB or more, which edition 1
writes in a way of one centre, is refused.

`ingest` reads it itself: the `grib` crate reads edition 2 only.

This changes SPEC-0219 criterion 7: an edition 1 file is no longer refused for its edition.

## Acceptance criteria

1. **Given** a Saildocs reply, **then** its grid, run time, times and fields are those ecCodes reads.
2. **Given** its values, **then** they are ecCodes' within the packing's step.
3. **Given** a field that is not one of those listed, **then** it is counted as not read.
4. **Given** a file that is cut short, has a wrong length or any other bytes, **then** it is refused
   or read in part, and nothing panics.

## Budgets

A value is decoded only when it is asked for, as for edition 2.

## Out of scope

- Other grids (Gaussian, Lambert), second-order and other packings, other parameter tables: #984
  covered what email forecast files use; others are added when a file needs them.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 4 | `ingest/src/grib/tests/edition1.rs` | unit |
