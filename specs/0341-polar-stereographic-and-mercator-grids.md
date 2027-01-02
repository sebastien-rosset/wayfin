# SPEC-0341: Polar stereographic and Mercator GRIB2 grids

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0046
- **Issues:** #1118 (tracker #988). Builds on SPEC-0219 and SPEC-0224.

## User story

As a skipper sailing in high latitudes or the tropics, I want to import forecast files on the grids
used there, so that their fields are not skipped.

## What this is

GRIB2 grid templates 3.20 (polar stereographic) and 3.10 (Mercator) are read as a Lambert grid is
(SPEC-0224): resampled to a grid of latitude and longitude of about the same spacing, with winds that
are given along the grid's axes turned to true east and north. A polar stereographic grid may hold
either pole, and then the resampled grid has every longitude up to that pole.

Read are grids on a sphere (6000 to 7000 km), spaced 100 m to 100 km where the spacing is true,
scanned eastward and northward; a polar stereographic grid of one pole; a Mercator grid that is not
turned from the equator and reaches no further than 89°. Others are skipped as a grid not read, and so
is one over the limits of points of SPEC-0224.

## Acceptance criteria

1. **Given** a polar stereographic or Mercator field of a kind read, **then** it is read on a latitude
   and longitude grid whose values are those of the file's grid at the same places, and points outside
   the file's grid are missing.
2. **Given** winds along the grid's axes, **then** they are turned to true east and north.
3. **Given** a polar stereographic grid that holds a pole, **then** the grid read has every longitude
   and reaches the pole.
4. **Given** a grid of a kind not read, **then** its fields are skipped; damaged bytes never panic.

## Tests

Files written by ecCodes (`tests/grib2/projected.py`).

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 4 | `ingest/src/grib/tests/projected.rs` | unit; fuzzed by the GRIB target of SPEC-0219 |

## Out of scope

- Other projections and ellipsoids: skipped as before.
