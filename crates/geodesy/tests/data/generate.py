#!/usr/bin/env python3
"""Generate the SPEC-0004 reference data from GeographicLib.

Run from anywhere:  python3 crates/geodesy/tests/data/generate.py

Needs GeographicLib 2.3 command-line tools (GeodSolve, RhumbSolve) on PATH and the Python
`geographiclib` package 2.1. Output is deterministic for a given seed and tool versions; the
script refuses to run with other versions so the committed files can be reproduced exactly.
See README.md in this folder for the files, their columns and how each value is produced.
"""

from __future__ import annotations

import math
import pathlib
import random
import subprocess
import sys

import geographiclib
from geographiclib.geodesic import Geodesic

SEED = 20261220
TOOL_VERSION = "2.3"
PYTHON_VERSION = "2.1"
# GeodSolve and RhumbSolve precision: lengths to 1e-10 m, angles to 1e-15 degrees.
PREC = "10"
HERE = pathlib.Path(__file__).resolve().parent
G = Geodesic.WGS84
# Mean radius, used only to scale the step of the intercept iteration (not in any result).
R_MEAN = 6371008.8
FULL = Geodesic.STANDARD | Geodesic.DISTANCE_IN | Geodesic.LONG_UNROLL


# --- formatting -------------------------------------------------------------------------------


def fin(x: float) -> str:
    """Input angle in degrees, rounded to 12 decimals (about 0.1 micrometre)."""
    s = f"{x:.12f}"
    if float(s) == 0.0:
        return "0.000000000000"
    return s


def lon_in(x: float) -> str:
    """Input longitude in (-180, 180], rounded to 12 decimals."""
    x = math.remainder(x, 360.0)
    s = fin(x)
    if s == "-180.000000000000":
        s = "180.000000000000"
    return s


def fdeg(x: float) -> str:
    """Output angle in degrees with 15 decimals, the precision of `-p 10`."""
    return f"{x:.15f}"


def fm(x: float) -> str:
    """Output length in metres with 10 decimals, the precision of `-p 10`."""
    s = f"{x:.10f}"
    if float(s) == 0.0:
        return "0.0000000000"
    return s


# --- tools ------------------------------------------------------------------------------------


def check_versions() -> None:
    for tool in ("GeodSolve", "RhumbSolve"):
        out = subprocess.run([tool, "--version"], capture_output=True, text=True, check=True)
        if f"version {TOOL_VERSION}" not in out.stdout:
            sys.exit(f"{tool}: need GeographicLib {TOOL_VERSION}, got {out.stdout.strip()}")
    if geographiclib.__version__ != PYTHON_VERSION:
        sys.exit(f"python geographiclib: need {PYTHON_VERSION}, got {geographiclib.__version__}")


def run_tool(args: list[str], lines: list[str]) -> list[list[str]]:
    """Run a GeographicLib tool on one input line per query; return the output fields."""
    if not lines:
        return []
    out = subprocess.run(args, input="\n".join(lines) + "\n", capture_output=True, text=True)
    rows = out.stdout.splitlines()
    if out.returncode != 0 or len(rows) != len(lines) or any("ERROR" in r for r in rows):
        sys.exit(f"{' '.join(args)} failed: {out.stderr.strip()} {rows[:3]}")
    return [r.split() for r in rows]


def geod_inverse(pairs: list[tuple[str, str, str, str]]) -> list[list[str]]:
    """GeodSolve -i -p 10: lat1 lon1 lat2 lon2 -> azi1 azi2 s12."""
    return run_tool(["GeodSolve", "-i", "-p", PREC], [" ".join(p) for p in pairs])


def geod_direct(rows: list[tuple[str, str, str, str]]) -> list[list[str]]:
    """GeodSolve -p 10: lat1 lon1 azi1 s12 -> lat2 lon2 azi2."""
    return run_tool(["GeodSolve", "-p", PREC], [" ".join(r) for r in rows])


def rhumb_line_inverse(pairs: list[tuple[str, str, str, str]]) -> list[list[str]]:
    """RhumbSolve -i -p 10: lat1 lon1 lat2 lon2 -> azi12 s12 S12."""
    return run_tool(["RhumbSolve", "-i", "-p", PREC], [" ".join(p) for p in pairs])


def rhumb_line_direct(rows: list[tuple[str, str, str, str]]) -> list[list[str]]:
    """RhumbSolve -p 10: lat1 lon1 azi12 s12 -> lat2 lon2 S12."""
    return run_tool(["RhumbSolve", "-p", PREC], [" ".join(r) for r in rows])


# --- random positions -------------------------------------------------------------------------


def uniform_lat(rng: random.Random, max_abs: float = 90.0) -> float:
    """Latitude uniform on the sphere, limited to |lat| <= max_abs."""
    while True:
        lat = math.degrees(math.asin(rng.uniform(-1.0, 1.0)))
        if abs(lat) <= max_abs:
            return lat


def uniform_lon(rng: random.Random) -> float:
    return rng.uniform(-180.0, 180.0)


def log_uniform(rng: random.Random, lo: float, hi: float) -> float:
    return math.exp(rng.uniform(math.log(lo), math.log(hi)))


def geod_end(lat: str, lon: str, azi: float, s: float) -> tuple[str, str]:
    d = G.Direct(float(lat), float(lon), azi, s)
    return fin(d["lat2"]), lon_in(d["lon2"])


# --- geodesic inverse and direct (criteria 1 and 2) -------------------------------------------


def geodesic_cases(rng: random.Random) -> list[tuple[str, str, str, str, str]]:
    cases: list[tuple[str, str, str, str, str]] = []

    def add(case: str, lat1: str, lon1: str, lat2: str, lon2: str) -> None:
        cases.append((case, lat1, lon1, lat2, lon2))

    for _ in range(400):
        add("random", fin(uniform_lat(rng)), lon_in(uniform_lon(rng)),
            fin(uniform_lat(rng)), lon_in(uniform_lon(rng)))
    # Short: 1 cm to 10 m.
    for _ in range(100):
        lat, lon = fin(uniform_lat(rng, 89.0)), lon_in(uniform_lon(rng))
        add("short", lat, lon, *geod_end(lat, lon, rng.uniform(-180, 180),
                                         log_uniform(rng, 0.01, 10.0)))
    # Long: 10,000 km to 20,000 km.
    for _ in range(100):
        lat, lon = fin(uniform_lat(rng)), lon_in(uniform_lon(rng))
        add("long", lat, lon, *geod_end(lat, lon, rng.uniform(-180, 180),
                                        rng.uniform(1.0e7, 2.0e7)))
    # Nearly antipodal: exactly antipodal, within 1 km of the antipode, and 1.2 km to 50 km.
    for i in range(60):
        lat1 = 0.0 if i % 6 == 0 else uniform_lat(rng)
        lon1 = uniform_lon(rng)
        alat, alon = fin(-float(fin(lat1))), lon_in(float(lon_in(lon1)) + 180.0)
        if i < 10:
            add("antipodal", fin(lat1), lon_in(lon1), alat, alon)
            continue
        r = log_uniform(rng, 1.0, 900.0) if i < 35 else log_uniform(rng, 1200.0, 50000.0)
        add("antipodal", fin(lat1), lon_in(lon1),
            *geod_end(alat, alon, rng.uniform(-180, 180), r))
    # Equatorial, including longitude differences beyond (1 - f) * 180 degrees, where the
    # shortest geodesic leaves the equator.
    for i in range(40):
        lon1 = uniform_lon(rng)
        if i < 28:
            dlon = rng.uniform(-179.0, 179.0)
        else:
            dlon = rng.choice((-1, 1)) * rng.uniform(179.4, 179.99)
        add("equatorial", "0.000000000000", lon_in(lon1), "0.000000000000", lon_in(lon1 + dlon))
    # Meridional: same meridian, and over a pole (longitudes 180 degrees apart).
    for i in range(40):
        lon1 = lon_in(uniform_lon(rng))
        lon2 = lon1 if i < 28 else lon_in(float(lon1) + 180.0)
        lat1, lat2 = fin(uniform_lat(rng, 89.0)), fin(uniform_lat(rng, 89.0))
        if float(lat1) == -float(lat2):
            lat2 = fin(float(lat2) + 1.0)
        add("meridional", lat1, lon1, lat2, lon2)
    # Polar: at or near a pole.
    for i in range(50):
        pole = rng.choice((90.0, -90.0))
        if i < 10:  # start at a pole
            add("polar", fin(pole), lon_in(uniform_lon(rng)),
                fin(uniform_lat(rng)), lon_in(uniform_lon(rng)))
        elif i < 20:  # end at a pole
            add("polar", fin(uniform_lat(rng)), lon_in(uniform_lon(rng)),
                fin(pole), lon_in(uniform_lon(rng)))
        elif i < 30:  # both within 1 degree of the same pole
            add("polar", fin(math.copysign(rng.uniform(89.0, 90.0), pole)),
                lon_in(uniform_lon(rng)),
                fin(math.copysign(rng.uniform(89.0, 90.0), pole)), lon_in(uniform_lon(rng)))
        elif i < 40:  # within 0.01 degree of a pole to anywhere
            add("polar", fin(math.copysign(rng.uniform(89.99, 90.0), pole)),
                lon_in(uniform_lon(rng)), fin(uniform_lat(rng)), lon_in(uniform_lon(rng)))
        elif i < 45:  # the same pole given with two different longitudes
            add("polar", fin(pole), lon_in(uniform_lon(rng)), fin(pole), lon_in(uniform_lon(rng)))
        else:  # pole to pole
            add("polar", fin(pole), lon_in(uniform_lon(rng)), fin(-pole), lon_in(uniform_lon(rng)))
    # Crossing the antimeridian, a few starting exactly on it.
    for i in range(30):
        lon1 = 180.0 if i < 5 else rng.uniform(170.0, 180.0)
        lon2 = rng.uniform(-180.0, -170.0)
        a, b = (lon1, lon2) if i % 2 == 0 else (lon2, lon1)
        add("antimeridian", fin(uniform_lat(rng, 80.0)), lon_in(a),
            fin(uniform_lat(rng, 80.0)), lon_in(b))
    # Coincident.
    for lat, lon in (("0", "0"), ("45.5", "-120.25"), ("-33.9", "151.2"), ("12.5", "180")):
        add("coincident", fin(float(lat)), lon_in(float(lon)), fin(float(lat)), lon_in(float(lon)))
    return cases


def write_geodesic(rng: random.Random) -> None:
    cases = geodesic_cases(rng)
    inv = geod_inverse([c[1:] for c in cases])
    with open(HERE / "geodesic_inverse.csv", "w") as f:
        f.write("# SPEC-0004 criterion 1. Generated by generate.py; see README.md.\n")
        f.write("# Inputs in degrees; azi1, azi2 in degrees; s12 in metres.\n")
        f.write("# Reference: GeodSolve -i -p 10 (GeographicLib 2.3).\n")
        f.write("case,lat1,lon1,lat2,lon2,azi1,azi2,s12\n")
        for c, (azi1, azi2, s12) in zip(cases, inv):
            f.write(",".join((*c, azi1, azi2, s12)) + "\n")
    # The direct problem from each start, with the reference initial azimuth and distance.
    starts = [(c[1], c[2], o[0], o[2]) for c, o in zip(cases, inv)]
    out = geod_direct(starts)
    with open(HERE / "geodesic_direct.csv", "w") as f:
        f.write("# SPEC-0004 criterion 2. Generated by generate.py; see README.md.\n")
        f.write("# Inputs lat1, lon1, azi1 in degrees and s12 in metres, from\n")
        f.write("# geodesic_inverse.csv. Reference: GeodSolve -p 10 (GeographicLib 2.3).\n")
        f.write("case,lat1,lon1,azi1,s12,lat2,lon2,azi2\n")
        for c, s, (lat2, lon2, azi2) in zip(cases, starts, out):
            f.write(",".join((c[0], *s, lat2, lon2, azi2)) + "\n")


# --- rhumb lines (criterion 3) ----------------------------------------------------------------


def rhumb_line_cases(rng: random.Random) -> list[tuple[str, str, str, str, str]]:
    cases: list[tuple[str, str, str, str, str]] = []

    def add(case: str, lat1: str, lon1: str, lat2: str, lon2: str) -> None:
        cases.append((case, lat1, lon1, lat2, lon2))

    for _ in range(200):
        lat1, lon1 = fin(uniform_lat(rng, 89.9)), uniform_lon(rng)
        dlon = rng.uniform(-179.9, 179.9)
        add("random", lat1, lon_in(lon1), fin(uniform_lat(rng, 89.9)), lon_in(lon1 + dlon))
    # Short: 100 m to 10 km.
    shorts = []
    for _ in range(20):
        shorts.append((fin(uniform_lat(rng, 80.0)), lon_in(uniform_lon(rng)),
                       fin(rng.uniform(-180, 180)), fm(log_uniform(rng, 100.0, 10000.0))))
    for s, (lat2, lon2, _area) in zip(shorts, rhumb_line_direct(shorts)):
        add("short", s[0], s[1], fin(float(lat2)), lon_in(float(lon2)))
    # Along a parallel, including the equator.
    for i in range(40):
        lat = 0.0 if i < 5 else uniform_lat(rng, 85.0)
        lon1 = uniform_lon(rng)
        add("parallel", fin(lat), lon_in(lon1), fin(lat), lon_in(lon1 + rng.uniform(-179.9, 179.9)))
    # Along a meridian.
    for _ in range(40):
        lon = lon_in(uniform_lon(rng))
        add("meridian", fin(uniform_lat(rng, 89.9)), lon, fin(uniform_lat(rng, 89.9)), lon)
    # Crossing the antimeridian.
    for i in range(40):
        lon1 = 180.0 if i < 5 else rng.uniform(170.0, 180.0)
        lon2 = rng.uniform(-180.0, -170.0)
        a, b = (lon1, lon2) if i % 2 == 0 else (lon2, lon1)
        add("antimeridian", fin(uniform_lat(rng, 85.0)), lon_in(a),
            fin(uniform_lat(rng, 85.0)), lon_in(b))
    # Ending at a pole.
    for i in range(20):
        pole = 90.0 if i % 2 == 0 else -90.0
        add("pole_end", fin(uniform_lat(rng, 89.0)), lon_in(uniform_lon(rng)),
            fin(pole), lon_in(uniform_lon(rng)))
    # Coincident (not at a pole, where RhumbSolve leaves the course undefined).
    for lat, lon in (("0", "0"), ("45.5", "-120.25"), ("12.5", "180")):
        add("coincident", fin(float(lat)), lon_in(float(lon)), fin(float(lat)), lon_in(float(lon)))
    return cases


def write_rhumb_line(rng: random.Random) -> None:
    cases = rhumb_line_cases(rng)
    inv = rhumb_line_inverse([c[1:] for c in cases])
    with open(HERE / "rhumb_line_inverse.csv", "w") as f:
        f.write("# SPEC-0004 criterion 3. Generated by generate.py; see README.md.\n")
        f.write("# Inputs in degrees; azi12 (course) in degrees; s12 in metres.\n")
        f.write("# Reference: RhumbSolve -i -p 10 (GeographicLib 2.3).\n")
        f.write("case,lat1,lon1,lat2,lon2,azi12,s12\n")
        for c, (azi12, s12, _area) in zip(cases, inv):
            f.write(",".join((*c, azi12, s12)) + "\n")
    starts = [(c[1], c[2], o[0], o[1]) for c, o in zip(cases, inv)]
    out = rhumb_line_direct(starts)
    with open(HERE / "rhumb_line_direct.csv", "w") as f:
        f.write("# SPEC-0004 criterion 3. Generated by generate.py; see README.md.\n")
        f.write("# Inputs lat1, lon1, azi12 in degrees and s12 in metres, from\n")
        f.write("# rhumb_line_inverse.csv. Reference: RhumbSolve -p 10 (GeographicLib 2.3).\n")
        f.write("# Rows ending exactly at a pole, where RhumbSolve reports no longitude, use the\n")
        f.write("# pole from rhumb_line_inverse.csv (source = inverse).\n")
        f.write("case,lat1,lon1,azi12,s12,lat2,lon2,source\n")
        for c, s, (lat2, lon2, _area) in zip(cases, starts, out):
            if "nan" in (lat2.lower(), lon2.lower()):
                if c[0] != "pole_end":
                    sys.exit(f"RhumbSolve direct gave NaN outside a pole case: {c}")
                lat2, lon2, source = c[3], c[4], "inverse"
            else:
                source = "RhumbSolve"
            f.write(",".join((c[0], *s, lat2, lon2, source)) + "\n")


# --- legs: cross-track, along-track and distance to a segment (criteria 7 and 8) ---------------


class LegCase:
    """A leg, a test position, and the construction that placed it."""

    def __init__(self, case: str, kind: str, lat1: str, lon1: str, lat2: str, lon2: str):
        self.case, self.kind = case, kind
        self.lat1, self.lon1, self.lat2, self.lon2 = lat1, lon1, lat2, lon2
        self.azi = 0.0  # initial azimuth (geodesic) or course (rhumb line), degrees
        self.length = 0.0  # metres
        self.t = 0.0  # constructed along-track distance, metres
        self.d = 0.0  # constructed signed cross-track distance, metres
        self.plat = self.plon = ""
        self.along = self.cross = 0.0
        self.foot = ("", "")


def positions_on_legs(legs: list[LegCase], s: list[float]) -> list[tuple[float, float, float]]:
    """(lat, lon, azimuth of the leg there) at signed distance s from each leg's start."""
    out: list[tuple[float, float, float] | None] = [None] * len(legs)
    rhumb_line_idx = [i for i, leg in enumerate(legs) if leg.kind == "rhumb_line"]
    rows = [(legs[i].lat1, legs[i].lon1, fdeg(legs[i].azi), fm(s[i])) for i in rhumb_line_idx]
    for i, (lat, lon, _area) in zip(rhumb_line_idx, rhumb_line_direct(rows)):
        out[i] = (float(lat), float(lon), legs[i].azi)
    for i, leg in enumerate(legs):
        if leg.kind == "geodesic":
            p = G.Line(float(leg.lat1), float(leg.lon1), leg.azi, FULL).Position(s[i], FULL)
            out[i] = (p["lat2"], p["lon2"], p["azi2"])
    return [o for o in out if o is not None]


def set_leg_geometry(legs: list[LegCase]) -> None:
    """Initial azimuth or course, and length, of each leg from its end points."""
    rhumb_line_idx = [i for i, leg in enumerate(legs) if leg.kind == "rhumb_line"]
    pairs = [(legs[i].lat1, legs[i].lon1, legs[i].lat2, legs[i].lon2) for i in rhumb_line_idx]
    for i, (azi12, s12, _area) in zip(rhumb_line_idx, rhumb_line_inverse(pairs)):
        if s12 == "0.0000000000":
            azi12 = "0"
        legs[i].azi, legs[i].length = float(azi12), float(s12)
    for leg in legs:
        if leg.kind == "geodesic":
            r = G.Inverse(float(leg.lat1), float(leg.lon1), float(leg.lat2), float(leg.lon2))
            leg.azi, leg.length = r["azi1"], r["s12"]


def place_test_positions(legs: list[LegCase]) -> None:
    """Put each test position at along-track t and signed cross-track d (positive to starboard):
    the foot X0 on the leg at distance t, then a geodesic of length d leaving X0 at a right angle
    to starboard. X0 is then where the perpendicular from the position meets the leg."""
    feet = positions_on_legs(legs, [leg.t for leg in legs])
    for leg, (lat, lon, azi) in zip(legs, feet):
        p = G.Direct(lat, lon, azi + 90.0, leg.d)
        leg.plat, leg.plon = fin(p["lat2"]), lon_in(p["lon2"])


def intercept(legs: list[LegCase]) -> None:
    """The intercept method: find X on the (extended) leg where the geodesic from X to the test
    position P meets the leg at a right angle. Along-track is the signed distance from the
    start to X along the leg; cross-track is the length of X to P, positive when P is to
    starboard. Starts from the leg's start point; the step is the spherical along-track of P
    seen from the current X, which converges quickly on the ellipsoid."""
    s = [0.0] * len(legs)
    last_step = [math.inf] * len(legs)
    for _ in range(60):
        xs = positions_on_legs(legs, s)
        for i, (leg, (lat, lon, azi)) in enumerate(zip(legs, xs)):
            r = G.Inverse(lat, lon, float(leg.plat), float(leg.plon))
            d, alpha = r["s12"], math.radians(r["azi1"] - azi)
            step = R_MEAN * math.atan2(math.sin(d / R_MEAN) * math.cos(alpha),
                                       math.cos(d / R_MEAN))
            if leg.length == 0.0:
                step = 0.0
            s[i] += step
            last_step[i] = abs(step)
            leg.cross = d if math.sin(alpha) >= 0.0 else -d
            if d < 1e-9:
                leg.cross = 0.0
        if max(last_step) < 1e-9:
            break
    worst = max(last_step)
    if not worst <= 1e-8:
        sys.exit(f"intercept iteration did not converge: last step {worst} m")
    for leg, si in zip(legs, s):
        leg.along = si
    # Final cross-track and foot at the converged along-track distance.
    xs = positions_on_legs(legs, s)
    for leg, (lat, lon, azi) in zip(legs, xs):
        r = G.Inverse(lat, lon, float(leg.plat), float(leg.plon))
        alpha = math.radians(r["azi1"] - azi)
        leg.cross = r["s12"] if math.sin(alpha) >= 0.0 else -r["s12"]
        if r["s12"] < 1e-9 or leg.length == 0.0:
            leg.cross = r["s12"]
        leg.foot = (fdeg(lat), fdeg(math.remainder(lon, 360.0)))


def leg_cases(rng: random.Random) -> list[LegCase]:
    legs: list[LegCase] = []
    # Ends of rhumb-line legs are found with RhumbSolve in one batch below.
    rhumb_line_pending: list[tuple[LegCase, str, float, float]] = []

    def add(case: str, kind: str, lat1: float, lon1: float, azi: float, length: float,
            t_range: tuple[float, float], d_max: float) -> None:
        leg = LegCase(case, kind, fin(lat1), lon_in(lon1), "", "")
        leg.t = rng.uniform(*t_range)  # fraction of the length, scaled later
        leg.d = rng.uniform(-d_max, d_max)
        if kind == "geodesic":
            leg.lat2, leg.lon2 = geod_end(leg.lat1, leg.lon1, azi, length)
        else:
            rhumb_line_pending.append((leg, fdeg(azi), length, 0.0))
        legs.append(leg)

    def add_to(case: str, kind: str, lat1: float, lon1: float, lat2: float, lon2: float,
               t_range: tuple[float, float], d_max: float) -> None:
        leg = LegCase(case, kind, fin(lat1), lon_in(lon1), fin(lat2), lon_in(lon2))
        leg.t = rng.uniform(*t_range)
        leg.d = rng.uniform(-d_max, d_max)
        legs.append(leg)

    whole = (-0.25, 1.25)
    for kind in ("geodesic", "rhumb_line"):
        max_lat = 90.0 if kind == "geodesic" else 80.0
        for _ in range(120):
            add("random", kind, uniform_lat(rng, max_lat), uniform_lon(rng),
                rng.uniform(-180, 180), rng.uniform(1.0e3, 1.0e6), whole, 1.0e5)
        for _ in range(30):  # short legs, positions close to them
            length = log_uniform(rng, 10.0, 1000.0)
            add("short", kind, uniform_lat(rng, 80.0), uniform_lon(rng),
                rng.uniform(-180, 180), length, whole, 0.5 * length)
        for _ in range(30):  # crossing the antimeridian (eastbound or westbound)
            east = rng.random() < 0.5
            lon1 = rng.uniform(177.0, 180.0) if east else rng.uniform(-180.0, -177.0)
            azi = rng.uniform(45.0, 135.0) if east else rng.uniform(-135.0, -45.0)
            add("antimeridian", kind, uniform_lat(rng, 60.0), lon1, azi,
                rng.uniform(4.0e5, 1.0e6), whole, 1.0e5)
        for _ in range(10):  # along a meridian
            add("meridian", kind, uniform_lat(rng, 70.0), uniform_lon(rng),
                rng.choice((0.0, 180.0)), rng.uniform(1.0e3, 1.0e6), whole, 1.0e5)
        if kind == "geodesic":
            for _ in range(10):  # along the equator
                add("parallel", kind, 0.0, uniform_lon(rng), rng.choice((90.0, -90.0)),
                    rng.uniform(1.0e3, 1.0e6), whole, 1.0e5)
            for _ in range(10):  # high latitudes, passing near a pole
                add("polar", kind, math.copysign(rng.uniform(80.0, 89.0), rng.uniform(-1, 1)),
                    uniform_lon(rng), rng.uniform(-30.0, 30.0), rng.uniform(1.0e5, 1.0e6),
                    whole, 1.0e5)
            for _ in range(10):  # ending at a pole
                pole = rng.choice((90.0, -90.0))
                add_to("pole_end", kind, math.copysign(rng.uniform(81.1, 85.0), pole),
                       uniform_lon(rng), pole, uniform_lon(rng), whole, 5.0e4)
        else:
            for _ in range(10):  # along a parallel
                lat = uniform_lat(rng, 70.0)
                add("parallel", kind, lat, uniform_lon(rng), rng.choice((90.0, -90.0)),
                    rng.uniform(1.0e3, 1.0e6), whole, 1.0e5)
            for _ in range(10):  # ending at a pole; positions stay short of the pole
                pole = rng.choice((90.0, -90.0))
                add_to("pole_end", kind, math.copysign(rng.uniform(81.1, 85.0), pole),
                       uniform_lon(rng), pole, uniform_lon(rng), (-0.25, 0.8), 5.0e4)
        for i in range(10):  # zero length
            lat, lon = uniform_lat(rng), uniform_lon(rng)
            if i == 0:
                lat = 90.0
            add_to("zero_length", kind, lat, lon, lat, lon, (0.0, 0.0), 1.0e5)
    ends = rhumb_line_direct([(leg.lat1, leg.lon1, azi, fm(length))
                         for leg, azi, length, _ in rhumb_line_pending])
    for (leg, _azi, _length, _), (lat2, lon2, _area) in zip(rhumb_line_pending, ends):
        leg.lat2, leg.lon2 = fin(float(lat2)), lon_in(float(lon2))
    return legs


def write_legs(rng: random.Random) -> None:
    legs = leg_cases(rng)
    set_leg_geometry(legs)
    zero = [leg for leg in legs if leg.length == 0.0]
    nonzero = [leg for leg in legs if leg.length != 0.0]
    for leg in nonzero:
        leg.t *= leg.length
    place_test_positions(nonzero)
    for leg in zero:  # anywhere within 100 km of the point, sometimes on it
        dist = 0.0 if leg is zero[1] else abs(leg.d)
        p = G.Direct(float(leg.lat1), float(leg.lon1), rng.uniform(-180, 180), dist)
        leg.plat, leg.plon = fin(p["lat2"]), lon_in(p["lon2"])
    intercept(nonzero)
    # The iteration starts at the leg's start, independent of the construction; both must agree.
    for leg in nonzero:
        if not (abs(leg.along - leg.t) <= 1e-6 and abs(leg.cross - leg.d) <= 1e-6):
            sys.exit(f"intercept disagrees with construction for {leg.case} {leg.kind}: "
                     f"along {leg.along} vs {leg.t}, cross {leg.cross} vs {leg.d}")
    for leg in zero:
        r = G.Inverse(float(leg.lat1), float(leg.lon1), float(leg.plat), float(leg.plon))
        leg.cross, leg.along, leg.foot = r["s12"], 0.0, (leg.lat1, leg.lon1)

    with open(HERE / "legs.csv", "w") as f:
        f.write("# SPEC-0004 criteria 7 and 8. Generated by generate.py; see README.md.\n")
        f.write("# A leg (kind geodesic or rhumb_line) from (lat1, lon1) to (lat2, lon2) and a\n")
        f.write("# position (plat, plon), in degrees. cross_track and along_track (metres) come\n")
        f.write("# from the intercept method on GeographicLib; cross_track is positive to\n")
        f.write("# starboard. segment_distance (metres) and (closest_lat, closest_lon) are the\n")
        f.write("# distance to the leg segment and the closest point on it.\n")
        f.write("case,kind,lat1,lon1,lat2,lon2,plat,plon,cross_track,along_track,"
                "segment_distance,closest_lat,closest_lon\n")
        for leg in legs:
            if leg.length == 0.0 or 0.0 <= leg.along <= leg.length:
                seg, closest = abs(leg.cross), leg.foot
            else:
                ds = G.Inverse(float(leg.lat1), float(leg.lon1),
                               float(leg.plat), float(leg.plon))["s12"]
                de = G.Inverse(float(leg.lat2), float(leg.lon2),
                               float(leg.plat), float(leg.plon))["s12"]
                seg, closest = (ds, (leg.lat1, leg.lon1)) if ds <= de else \
                    (de, (leg.lat2, leg.lon2))
            check_segment_distance(leg, seg)
            f.write(",".join((leg.case, leg.kind, leg.lat1, leg.lon1, leg.lat2, leg.lon2,
                              leg.plat, leg.plon, fm(leg.cross), fm(leg.along), fm(seg),
                              *closest)) + "\n")


def check_segment_distance(leg: LegCase, seg: float) -> None:
    """Brute force: no sampled point of the segment is closer than the reference."""
    if leg.length == 0.0:
        return
    n = 200
    samples = positions_on_legs([leg] * (n + 1), [leg.length * k / n for k in range(n + 1)])
    nearest = min(G.Inverse(lat, lon, float(leg.plat), float(leg.plon))["s12"]
                  for lat, lon, _ in samples)
    if not (nearest - leg.length / n <= seg <= nearest + 1e-6):
        sys.exit(f"segment distance {seg} disagrees with sampling {nearest} for {leg.case}")


def check_leg_lengths() -> None:
    """SPEC-0004 criterion 7: legs up to 1,000 km, positions up to 100 km from them."""
    lines = (HERE / "legs.csv").read_text().splitlines()
    rows = [line.split(",") for line in lines if not line.startswith("#")][1:]
    for r in rows:
        kind, lat1, lon1, lat2, lon2 = r[1], *map(float, r[2:6])
        if kind == "geodesic":
            length = G.Inverse(lat1, lon1, lat2, lon2)["s12"]
        else:
            length = float(rhumb_line_inverse([(r[2], r[3], r[4], r[5])])[0][1])
        if not (length <= 1.0e6 and abs(float(r[8])) <= 1.0e5 + 1e-6):
            sys.exit(f"leg too long or position too far: {r}")


def main() -> None:
    check_versions()
    write_geodesic(random.Random(SEED))
    write_rhumb_line(random.Random(SEED + 1))
    write_legs(random.Random(SEED + 2))
    check_leg_lengths()
    for path in sorted(HERE.glob("*.csv")):
        for n, line in enumerate(path.read_text().splitlines(), 1):
            fields = line.lower().split(",")
            if not line.startswith("#") and any(x in ("nan", "-nan", "inf", "-inf") for x in fields):
                sys.exit(f"{path.name}:{n}: non-finite value")


if __name__ == "__main__":
    main()
