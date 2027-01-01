# NOAA tide and current predictions

From NOAA CO-OPS (`api.tidesandcurrents.noaa.gov`), public domain, fetched 2026-12-31. One file for
each station: the mean level above chart datum (MLLW, m) or the mean flow (m/s), the harmonic
constituents (name, amplitude in m or m/s, Greenwich phase in degrees, and for tide stations NOAA's
speed in degrees an hour), and NOAA's own predictions (`at` milliseconds since 1970 UTC, value).

Stations: 9447130 Seattle, 9414290 San Francisco, 8443970 Boston, 8761724 Grand Isle (heights);
PUG1515 West Point, bin 15 (stream along the flood axis, converted from knots).

`<station>-events.txt`: NOAA's own high and low waters, or slack waters and maxima (`bin=15`), for
the same days, fetched 2027-01-01 (SPEC-0300): a `days` line with the first and the last instant of
each run of days, then the kind, milliseconds since 1970 UTC and the value (m or m/s). NOAA also
lists the weakest point between two floods or two ebbs that have no slack between them, as a flood or
an ebb.
