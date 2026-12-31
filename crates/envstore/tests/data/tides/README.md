# NOAA tide and current predictions

From NOAA CO-OPS (`api.tidesandcurrents.noaa.gov`), public domain, fetched 2026-12-31. One file for
each station: the mean level above chart datum (MLLW, m) or the mean flow (m/s), the harmonic
constituents (name, amplitude in m or m/s, Greenwich phase in degrees, and for tide stations NOAA's
speed in degrees an hour), and NOAA's own predictions (`at` milliseconds since 1970 UTC, value).

Stations: 9447130 Seattle, 9414290 San Francisco, 8443970 Boston, 8761724 Grand Isle (heights);
PUG1515 West Point, bin 15 (stream along the flood axis, converted from knots).
