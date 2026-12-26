#!/usr/bin/env python3
"""Build the time zone file (SPEC-0155) from two named source releases.

    python3 tools/build_zone_file.py --map timezones-with-oceans.geojson.zip --map-release 2026f \\
        --rules tzdata-2026.6-py2.py3-none-any.whl --out zones.tzf

`--map` is the zipped GeoJSON of timezone-boundary-builder (data under ODbL 1.0). `--rules` is the
wheel of the `tzdata` package of PyPI, the IANA time zone database compiled to TZif. The date the
file says it was made is `--made`, else `SOURCE_DATE_EPOCH`, else now.

The format is read by `crates/timezones`; a change here is a change there, and a new format number.
"""

from __future__ import annotations

import argparse
import gzip
import io
import json
import math
import os
import re
import struct
import time
import zipfile

MAGIC = b"TZFILE"
FORMAT = 1
# Coordinates are whole ten-thousandths of a degree, about 11 m.
SCALE = 10_000
# How far a simplified outline may be from the true one, in metres.
TOLERANCE = 500.0
METRES_PER_DEGREE = 111_320.0
ATTRIBUTION = (
    "Zone map from timezone-boundary-builder, made from OpenStreetMap data, (c) OpenStreetMap "
    "contributors, simplified. It is made available under the Open Database License (ODbL) 1.0: "
    "https://opendatacommons.org/licenses/odbl/1-0/. Zone rules from the IANA time zone database "
    "(public domain)."
)


def simplify(points, tolerance=TOLERANCE):
    """Douglas-Peucker on a closed ring of (longitude, latitude), in metres on a local plane."""
    if len(points) <= 4:
        return points
    keep = bytearray(len(points))
    keep[0] = keep[-1] = 1
    # A ring starts and ends at the same point, so split it at the point farthest from it first.
    x0, y0 = points[0]
    far = max(range(len(points)), key=lambda i: (points[i][0] - x0) ** 2 + (points[i][1] - y0) ** 2)
    keep[far] = 1
    stack = [(0, far), (far, len(points) - 1)]
    limit = (tolerance / METRES_PER_DEGREE) ** 2
    while stack:
        first, last = stack.pop()
        if last - first < 2:
            continue
        ax, ay = points[first]
        bx, by = points[last]
        shrink = math.cos(math.radians((ay + by) / 2.0))
        dx, dy = (bx - ax) * shrink, by - ay
        length = dx * dx + dy * dy
        worst, index = -1.0, first
        for i in range(first + 1, last):
            px, py = (points[i][0] - ax) * shrink, points[i][1] - ay
            t = 0.0 if length == 0.0 else max(0.0, min(1.0, (px * dx + py * dy) / length))
            d = (px - t * dx) ** 2 + (py - t * dy) ** 2
            if d > worst:
                worst, index = d, i
        if worst > limit:
            keep[index] = 1
            stack.append((first, index))
            stack.append((index, last))
    return [p for p, k in zip(points, keep) if k]


def quantize(ring):
    """The ring in file units, without repeats and without the closing point."""
    out = []
    for longitude, latitude in ring:
        point = (round(longitude * SCALE), round(latitude * SCALE))
        if not out or out[-1] != point:
            out.append(point)
    if len(out) > 1 and out[0] == out[-1]:
        out.pop()
    return out


def varint(value, out):
    while value >= 0x80:
        out.append((value & 0x7F) | 0x80)
        value >>= 7
    out.append(value)


def zigzag(value):
    return value * 2 if value >= 0 else -value * 2 - 1


def text(value, out):
    data = value.encode("utf-8")
    out.write(struct.pack("<H", len(data)))
    out.write(data)


def encode(zones, rules_release, map_release, made):
    """The file's bytes. `zones` maps a name to (TZif bytes, polygons), a polygon being rings."""
    out = io.BytesIO()
    out.write(MAGIC)
    out.write(struct.pack("<HQ", FORMAT, made))
    text(rules_release, out)
    text(map_release, out)
    text(ATTRIBUTION, out)
    rules = []
    index = {}
    for name in sorted(zones):
        data = zones[name][0]
        if data not in index:
            index[data] = len(rules)
            rules.append(data)
    out.write(struct.pack("<H", len(rules)))
    for data in rules:
        out.write(struct.pack("<I", len(data)))
        out.write(data)
    out.write(struct.pack("<H", len(zones)))
    for name in sorted(zones):
        data, polygons = zones[name]
        text(name, out)
        out.write(struct.pack("<HI", index[data], len(polygons)))
        for rings in polygons:
            body = bytearray()
            varint(len(rings), body)
            for ring in rings:
                varint(len(ring), body)
                x = y = 0
                for px, py in ring:
                    varint(zigzag(px - x), body)
                    varint(zigzag(py - y), body)
                    x, y = px, py
            out.write(body)
    # No name and no time in the gzip header, so the same inputs give the same bytes.
    return gzip.compress(out.getvalue(), compresslevel=9, mtime=0)


def outlines(features, tolerance=TOLERANCE):
    """Zone name to its simplified polygons. A ring too small to be an area is left out."""
    zones = {}
    for feature in features:
        geometry = feature["geometry"]
        polygons = geometry["coordinates"]
        if geometry["type"] == "Polygon":
            polygons = [polygons]
        kept = []
        for polygon in polygons:
            rings = [quantize(simplify(ring, tolerance)) for ring in polygon]
            if len(rings[0]) >= 3:
                kept.append([ring for ring in rings if len(ring) >= 3])
        zones.setdefault(feature["properties"]["tzid"], []).extend(kept)
    return zones


def read_rules(wheel):
    """The IANA release and every zone name with its TZif bytes, from the `tzdata` wheel."""
    with zipfile.ZipFile(wheel) as archive:
        init = archive.read("tzdata/__init__.py").decode("utf-8")
        release = re.search(r'^IANA_VERSION = "(\w+)"', init, re.MULTILINE).group(1)
        names = archive.read("tzdata/zones").decode("utf-8").split()
        return release, {name: archive.read("tzdata/zoneinfo/" + name) for name in names}


def build(map_zip, map_release, wheel, made, tolerance=TOLERANCE):
    """The file's bytes from the two sources."""
    rules_release, rules = read_rules(wheel)
    with zipfile.ZipFile(map_zip) as archive:
        (member,) = [n for n in archive.namelist() if n.endswith(".json")]
        with archive.open(member) as handle:
            features = json.load(handle)["features"]
    shapes = outlines(features, tolerance)
    unknown = sorted(set(shapes) - set(rules))
    if unknown:
        raise SystemExit("the map names zones that the rules lack: " + ", ".join(unknown))
    zones = {name: (data, shapes.get(name, [])) for name, data in rules.items()}
    return encode(zones, rules_release, map_release, made)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--map", required=True)
    parser.add_argument("--map-release", required=True)
    parser.add_argument("--rules", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--made", type=int)
    parser.add_argument("--tolerance", type=float, default=TOLERANCE)
    args = parser.parse_args()
    made = args.made
    if made is None:
        made = int(os.environ.get("SOURCE_DATE_EPOCH") or time.time())
    data = build(args.map, args.map_release, args.rules, made, args.tolerance)
    with open(args.out, "wb") as handle:
        handle.write(data)
    print(f"{args.out}: {len(data)} bytes, {len(gzip.decompress(data))} unpacked")


if __name__ == "__main__":
    main()
