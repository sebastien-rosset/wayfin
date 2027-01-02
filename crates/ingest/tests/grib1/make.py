"""Writes `*.expected`: what ecCodes reads in each GRIB1 file of this folder.

Run from this folder with the `eccodes` package installed:  python3 make.py
A line per message: parameter, valid time (UTC), rows, columns, points without a value, then the
sum of the values and the values at four points, as row (from the south) and column.
"""

import datetime
import pathlib

import eccodes

AT = [(0, 0), (1, 2), (-1, -1), (-2, 1)]


def lines(path):
    with path.open("rb") as file:
        while (message := eccodes.codes_grib_new_from_file(file)) is not None:
            get = lambda key: eccodes.codes_get(message, key)
            rows, columns = get("Nj"), get("Ni")
            points = {}
            iterator = eccodes.codes_grib_iterator_new(message, 0)
            while found := eccodes.codes_grib_iterator_next(iterator):
                latitude, longitude, value = found
                points[(latitude, longitude)] = value
            missing = get("missingValue")
            south_to_north = sorted(points, key=lambda at: (at[0], at[1]))
            values = [points[at] for at in south_to_north]
            if get("bitmapPresent"):
                values = [None if value == missing else value for value in values]
            valid = datetime.datetime.strptime(
                f"{get('validityDate')}{get('validityTime'):04}", "%Y%m%d%H%M"
            ).replace(tzinfo=datetime.timezone.utc)
            fields = [
                get("indicatorOfParameter"),
                int(valid.timestamp()),
                rows,
                columns,
                sum(value is None for value in values),
                f"{sum(value for value in values if value is not None):.6f}",
            ]
            for row, column in AT:
                value = values[(row % rows) * columns + column % columns]
                fields.append("-" if value is None else f"{value:.6f}")
            yield " ".join(map(str, fields))
            eccodes.codes_release(message)


for path in sorted(pathlib.Path(".").glob("*.grb")):
    path.with_suffix(".expected").write_text("".join(f"{line}\n" for line in lines(path)))
