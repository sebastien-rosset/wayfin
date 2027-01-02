"""Writes GRIB2 test files on polar stereographic and Mercator grids with ecCodes.

Each file holds the pressure as a linear function of the place, and a wind of 10 m/s along the
grid's x axis and 0 along its y axis, marked as relative to the grid.
"""
import sys
import eccodes as ec
import numpy as np

out = sys.argv[1]

def message(name, setup, category, number, level_type, level, values_of):
    h = ec.codes_grib_new_from_samples("GRIB2")
    ec.codes_set(h, "centre", 7)
    ec.codes_set(h, "dataDate", 20261230)
    ec.codes_set(h, "dataTime", 1200)
    setup(h)
    ec.codes_set(h, "shapeOfTheEarth", 6)
    ec.codes_set(h, "resolutionAndComponentFlags", 0x08)
    ec.codes_set(h, "discipline", 0)
    ec.codes_set(h, "parameterCategory", category)
    ec.codes_set(h, "parameterNumber", number)
    ec.codes_set(h, "typeOfFirstFixedSurface", level_type)
    ec.codes_set(h, "scaleFactorOfFirstFixedSurface", 0)
    ec.codes_set(h, "scaledValueOfFirstFixedSurface", level)
    lats = ec.codes_get_array(h, "latitudes")
    lons = ec.codes_get_array(h, "longitudes")
    ec.codes_set(h, "bitsPerValue", 16)
    ec.codes_set_values(h, values_of(lats, lons))
    data = ec.codes_get_message(h)
    ec.codes_release(h)
    return data, lats, lons

def polar(nx, ny, lat1, lon1, lov, lad, spacing, south):
    def setup(h):
        ec.codes_set(h, "gridType", "polar_stereographic")
        ec.codes_set(h, "Nx", nx)
        ec.codes_set(h, "Ny", ny)
        ec.codes_set(h, "latitudeOfFirstGridPointInDegrees", lat1)
        ec.codes_set(h, "longitudeOfFirstGridPointInDegrees", lon1)
        ec.codes_set(h, "orientationOfTheGridInDegrees", lov)
        ec.codes_set(h, "LaDInDegrees", lad)
        ec.codes_set(h, "DxInMetres", spacing)
        ec.codes_set(h, "DyInMetres", spacing)
        ec.codes_set(h, "projectionCentreFlag", 128 if south else 0)
        ec.codes_set(h, "scanningMode", 0x40)
        ec.codes_set(h, "numberOfDataPoints", nx * ny)
        ec.codes_set(h, "numberOfValues", nx * ny)
    return setup

def mercator(ni, nj, lat1, lon1, lat2, lon2, lad, spacing):
    def setup(h):
        ec.codes_set(h, "gridType", "mercator")
        ec.codes_set(h, "Ni", ni)
        ec.codes_set(h, "Nj", nj)
        ec.codes_set(h, "latitudeOfFirstGridPointInDegrees", lat1)
        ec.codes_set(h, "longitudeOfFirstGridPointInDegrees", lon1)
        ec.codes_set(h, "latitudeOfLastGridPointInDegrees", lat2)
        ec.codes_set(h, "longitudeOfLastGridPointInDegrees", lon2)
        ec.codes_set(h, "LaDInDegrees", lad)
        ec.codes_set(h, "DiInMetres", spacing)
        ec.codes_set(h, "DjInMetres", spacing)
        ec.codes_set(h, "orientationOfTheGridInDegrees", 0)
        ec.codes_set(h, "scanningMode", 0x40)
        ec.codes_set(h, "numberOfDataPoints", ni * nj)
        ec.codes_set(h, "numberOfValues", ni * nj)
    return setup

cases = {
    # Alaska's waters, away from the pole.
    "polar-north": polar(40, 30, 50.0, 190.0, 210.0, 60.0, 40000, False),
    # Around the North Pole.
    "polar-pole": polar(31, 31, 74.0, 315.0, 0.0, 60.0, 80000, False),
    # South of Australia.
    "polar-south": polar(30, 25, -55.0, 120.0, 140.0, -60.0, 40000, True),
    # The tropical Pacific, across the 180th meridian.
    "mercator": mercator(40, 30, -10.0, 170.0, 10.5, 196.0, 20.0, 80000),
}

for name, setup in cases.items():
    def pressure(lats, lons):
        # Continuous everywhere, also round the pole and the antimeridian.
        rad = np.pi / 180
        return 101000 + 2000 * np.cos(lats * rad) * np.cos(lons * rad) + 1000 * np.sin(lats * rad)
    p, lats, lons = message(name, setup, 3, 1, 101, 0, pressure)
    u, _, _ = message(name, setup, 2, 2, 103, 10, lambda a, o: np.full(a.shape, 10.0))
    v, _, _ = message(name, setup, 2, 3, 103, 10, lambda a, o: np.full(a.shape, 0.0))
    open(f"{out}/{name}.grib2", "wb").write(p + u + v)
    h = ec.codes_new_from_message(p)
    nx = ec.codes_get(h, "Ni") if name == "mercator" else ec.codes_get(h, "Nx")
    ec.codes_release(h)
    # Where the file's points are, and the way its x axis points there (degrees from east).
    lines = [f"columns {nx}"]
    def point(at):
        a, o = np.radians(lats[at]), np.radians(lons[at])
        return np.array([np.cos(a) * np.cos(o), np.cos(a) * np.sin(o), np.sin(a)])
    for at in range(0, len(lats), 37):
        column = at % nx
        # The tangent of the row at the point, from three of its points: a chord to one neighbour
        # is some degrees off it near a pole.
        if 0 < column < nx - 1:
            tangent = point(at + 1) - point(at - 1)
        elif column == 0:
            tangent = -3 * point(at) + 4 * point(at + 1) - point(at + 2)
        else:
            tangent = 3 * point(at) - 4 * point(at - 1) + point(at - 2)
        a, o = np.radians(lats[at]), np.radians(lons[at])
        east = tangent @ np.array([-np.sin(o), np.cos(o), 0.0])
        north = tangent @ np.array([-np.sin(a) * np.cos(o), -np.sin(a) * np.sin(o), np.cos(a)])
        lines.append(f"{lats[at]:.6f} {lons[at]:.6f} {np.degrees(np.arctan2(north, east)):.3f}")
    open(f"{out}/{name}.expected-places", "w").write("\n".join(lines) + "\n")
    print(name, len(p), lats.min(), lats.max(), lons.min(), lons.max(), lats[0], lons[0], lats[-1], lons[-1])
