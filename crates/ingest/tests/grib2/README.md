# GRIB2 test files (SPEC-0219)

Small areas cut from published forecasts of 29 December 2026, 00 UTC, by `make.py`, with what ecCodes
reads in each (`*.expected`). Some are written again in another packing or scan order, and
`lambert.grib2` and `edition1.grib` are ecCodes samples.

| Files | Source | Terms |
| --- | --- | --- |
| `gfs-*`, and the variants made from them | NOAA GFS and GFS-Wave | US government work, public domain |
| `ecmwf-*` | ECMWF open data (IFS), changed: cut to a small area | CC BY 4.0, © European Centre for Medium-Range Weather Forecasts (ECMWF), www.ecmwf.int |
| `lambert.grib2`, `edition1.grib` | ecCodes samples | Apache-2.0 |

ECMWF does not accept liability for any error or omission in the data.

- `hrrr-lambert.grib2`: HRRR (NOAA, public domain), run 00 UTC 31 December 2026, hour 6, as the GRIB filter answers for 47 to 49 N, 125 to 122 W. `hrrr-lambert.expected-resampled`: the grid and sample points computed with PROJ 'lcc' on a sphere from what ecCodes reads.

- `icon-cells.grib2`: ICON-EU (Source: Deutscher Wetterdienst, CC BY 4.0), run 00 UTC 31 December 2026, hour 6, cut to the cells near 48.5 N 4.5 W less a disc, with their positions. `icon-cells.expected-resampled`: sample points computed with numpy from what ecCodes reads.

- `sky-*` (SPEC-0305), made by `make_sky.py`: cloud cover and precipitation of the same GFS, IFS and AIFS
  runs, cut to the same area, under the terms above. `sky-not-read.grib2` holds fields that are skipped.

- `polar-north`, `polar-pole`, `polar-south` and `mercator` (SPEC-0341): made-up values written by
  ecCodes 2.50 with `projected.py DIRECTORY`; each `.expected-places` holds some of the points as
  ecCodes places them, with the way the grid's x axis points there.
- `layers-*` (SPEC-0355), made by `make_layers.py`: cloud layers, visibility and precipitation type of the
  GFS, IFS and AIFS runs of 00 UTC 1 January 2027, cut to the same area, under the terms above.
