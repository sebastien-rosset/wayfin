#!/usr/bin/env python3
"""Build the coarse world map that the engine reads before any chart (SPEC-0286, ADR-0054).

    python3 tools/build_world_map.py OUT            # download the sources and write the map
    python3 tools/build_world_map.py OUT --from DIR # use the files already in DIR

The land is OpenStreetMap's simplified land polygons (ODbL), the lakes and names are Natural
Earth's (public domain). Only the Python standard library is used.

The file: a header, then one zlib block for the names and one for each tile. All integers of the
header are little-endian. Positions are in units of 1e-4 degree, longitude first.
"""

import argparse
import datetime
import io
import math
import pathlib
import struct
import sys
import tempfile
import urllib.request
import zipfile
import zlib

MAGIC = b"WORLDMAP1\n"
UNITS = 10_000
# Of each level: the side of a tile in degrees, how far a simplified coast may stray in degrees,
# and the highest rank of a name given.
LEVELS = ((90, 0.05, 1), (30, 0.005, 5), (5, 0.0, 99))
LAND, LAKE = 0, 1
CREDIT = "Land (c) OpenStreetMap contributors, ODbL 1.0. Lakes and names: Natural Earth."
OSM = "https://osmdata.openstreetmap.de/download/simplified-land-polygons-complete-3857.zip"
EARTH = "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/v5.1.2/"
LAKES = "10m_physical/ne_10m_lakes"
TOWNS = "10m_cultural/ne_10m_populated_places_simple"
SEAS = "10m_physical/ne_10m_geography_marine_polys"


def rings(shp: bytes):
    """The rings of the polygons of a shapefile, each a list of (x, y)."""
    for parts in shapes(shp):
        yield from parts


def shapes(shp: bytes):
    """The rings of each record of a shapefile, in the order of the records."""
    at = 100
    while at + 8 <= len(shp):
        length = struct.unpack_from(">i", shp, at + 4)[0] * 2
        body, at = at + 8, at + 8 + length
        if struct.unpack_from("<i", shp, body)[0] != 5:
            yield []
            continue
        parts, points = struct.unpack_from("<ii", shp, body + 36)
        starts = list(struct.unpack_from(f"<{parts}i", shp, body + 44)) + [points]
        first = body + 44 + 4 * parts
        found = []
        for start, end in zip(starts, starts[1:]):
            values = struct.unpack_from(f"<{2 * (end - start)}d", shp, first + 16 * start)
            found.append(list(zip(values[::2], values[1::2])))
        yield found


def middle(parts):
    """The middle of the box of the largest ring: of a sea cut at 180 degrees, on one side."""
    def box(ring):
        xs, ys = [x for x, _ in ring], [y for _, y in ring]
        return min(xs), min(ys), max(xs), max(ys)

    west, south, east, north = max(
        map(box, parts), key=lambda b: (b[2] - b[0]) * (b[3] - b[1])
    )
    return (west + east) / 2, (south + north) / 2


def records(dbf: bytes):
    """The records of a dBASE table as dictionaries of text."""
    count, header, size = struct.unpack_from("<IHH", dbf, 4)
    fields, at = [], 32
    while dbf[at] != 0x0D:
        fields.append((dbf[at : at + 11].split(b"\0")[0].decode("ascii"), dbf[at + 16]))
        at += 32
    for index in range(count):
        at, record = header + index * size + 1, {}
        for name, length in fields:
            record[name.lower()] = dbf[at : at + length].decode("utf-8", "replace").strip("\0 ")
            at += length
        yield record


def from_mercator(ring):
    """Web Mercator metres to degrees of longitude and latitude."""
    radius = 6378137.0
    return [
        (math.degrees(x / radius), math.degrees(2 * math.atan(math.exp(y / radius)) - math.pi / 2))
        for x, y in ring
    ]


def simplified(ring, tolerance):
    """Douglas-Peucker; None when the ring is too small to see at this tolerance."""
    if tolerance <= 0:
        return ring
    xs, ys = [x for x, _ in ring], [y for _, y in ring]
    if max(xs) - min(xs) < tolerance and max(ys) - min(ys) < tolerance:
        return None
    keep = [False] * len(ring)
    # A ring ends where it begins, so it is cut at the point farthest from there too.
    x0, y0 = ring[0]
    far = max(range(len(ring)), key=lambda i: (ring[i][0] - x0) ** 2 + (ring[i][1] - y0) ** 2)
    keep[0] = keep[far] = keep[-1] = True
    spans = [(0, far), (far, len(ring) - 1)]
    while spans:
        start, end = spans.pop()
        (ax, ay), (bx, by) = ring[start], ring[end]
        dx, dy = bx - ax, by - ay
        length = math.hypot(dx, dy)
        worst, at = tolerance, None
        for i in range(start + 1, end):
            px, py = ring[i][0] - ax, ring[i][1] - ay
            off = abs(dx * py - dy * px) / length if length else math.hypot(px, py)
            if off > worst:
                worst, at = off, i
        if at is not None:
            keep[at] = True
            spans += [(start, at), (at, end)]
    out = [point for point, kept in zip(ring, keep) if kept]
    return out if len(out) >= 4 else None


def half(ring, axis, edge, below):
    """The part of a closed ring on one side of a line (Sutherland-Hodgman)."""
    out = []
    for a, b in zip(ring[-1:] + ring[:-1], ring):
        a_in, b_in = (a[axis] <= edge) == below, (b[axis] <= edge) == below
        if a_in != b_in:
            t = (edge - a[axis]) / (b[axis] - a[axis])
            cross = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
            cross[axis] = edge
            out.append(tuple(cross))
        if b_in:
            out.append(b)
    return out


def tiled(ring, side):
    """The ring cut along the grid of `side` degrees: pairs of a tile and its part."""
    columns = [(x + 180) / side for x, _ in ring]
    rows = [(y + 90) / side for _, y in ring]
    last = (360 // side - 1, 180 // side - 1)
    spans = [
        (max(0, int(min(columns))), min(last[0], max(0, math.ceil(max(columns)) - 1))),
        (max(0, int(min(rows))), min(last[1], max(0, math.ceil(max(rows)) - 1))),
    ]

    def cut(part, spans):
        if len(part) < 3:
            return
        for axis, origin in ((0, -180), (1, -90)):
            low, high = spans[axis]
            if low < high:
                middle = (low + high) // 2
                edge = origin + (middle + 1) * side
                for below, span in ((True, (low, middle)), (False, (middle + 1, high))):
                    narrowed = list(spans)
                    narrowed[axis] = span
                    yield from cut(half(part, axis, edge, below), narrowed)
                return
        yield (spans[0][0], spans[1][0]), part

    yield from cut(ring, spans)


def varint(value: int, out: bytearray):
    value = (value << 1) ^ (value >> 63)
    while value >= 128:
        out.append(value & 127 | 128)
        value >>= 7
    out.append(value)


def encoded(parts):
    """The rings of a tile: their count, then of each its points as differences."""
    out, count = bytearray(), 0
    for ring in parts:
        steps, last = [], (0, 0)
        for x, y in ring:
            point = (round(x * UNITS), round(y * UNITS))
            if not steps or point != last:
                steps.append((point[0] - last[0], point[1] - last[1]))
                last = point
        if len(steps) < 3:
            continue
        count += 1
        varint(len(steps), out)
        for dx, dy in steps:
            varint(dx, out)
            varint(dy, out)
    head = bytearray()
    varint(count, head)
    return bytes(head + out) if count else None


def build(land, lakes, names, made: str) -> bytes:
    """The file for land and lake rings in degrees and names (rank, lon, lat, name)."""
    blocks, directory = [], []
    for level, (side, tolerance, _) in enumerate(LEVELS):
        for layer, source in ((LAND, land), (LAKE, lakes)):
            tiles = {}
            for ring in source:
                ring = simplified(ring, tolerance)
                if ring:
                    for tile, part in tiled(ring, side):
                        tiles.setdefault(tile, []).append(part)
            for (x, y), parts in sorted(tiles.items()):
                data = encoded(parts)
                if data:
                    directory.append((level, layer, x, y))
                    blocks.append(zlib.compress(data, 9))
    text = "".join(
        f"{rank}\t{lon:.4f}\t{lat:.4f}\t{' '.join(name.split())}\n"
        for rank, lon, lat, name in sorted(names)
    )
    named = zlib.compress(text.encode("utf-8"), 9)
    head = bytearray(MAGIC)
    for value in (made, CREDIT):
        head += struct.pack("<H", len(value.encode())) + value.encode()
    head += struct.pack("<B", len(LEVELS))
    for side, _, rank in LEVELS:
        head += struct.pack("<HB", side, rank)
    head += struct.pack("<II", len(named), len(blocks))
    for (level, layer, x, y), block in zip(directory, blocks):
        head += struct.pack("<BBHHI", level, layer, x, y, len(block))
    return bytes(head) + named + b"".join(blocks)


def fetch(url: str, into: pathlib.Path):
    if not into.exists():
        print(f"downloading {url}", file=sys.stderr)
        request = urllib.request.Request(url, headers={"User-Agent": "world-map-build"})
        with urllib.request.urlopen(request, timeout=600) as answer:
            into.write_bytes(answer.read())


def sources(folder: pathlib.Path):
    """Downloads into `folder` what is not there yet."""
    fetch(OSM, folder / "land.zip")
    for stem in (LAKES, TOWNS, SEAS):
        for ending in ("shp", "dbf"):
            fetch(f"{EARTH}{stem}.{ending}", folder / f"{stem.split('/')[1]}.{ending}")


def read(folder: pathlib.Path):
    """The land, the lakes and the names of the files in `folder`."""
    with zipfile.ZipFile(folder / "land.zip") as archive:
        shp = next(name for name in archive.namelist() if name.endswith(".shp"))
        land = [from_mercator(ring) for ring in rings(archive.read(shp))]

    def table(stem, ending):
        return (folder / f"{stem.split('/')[1]}.{ending}").read_bytes()

    lakes = list(rings(table(LAKES, "shp")))
    names = []
    for town in records(table(TOWNS, "dbf")):
        position = float(town["longitude"]), float(town["latitude"])
        names.append((int(float(town["scalerank"])), *position, town["name"]))
    for sea, parts in zip(records(table(SEAS, "dbf")), shapes(table(SEAS, "shp"))):
        if parts and sea.get("name"):
            rank = int(float(sea.get("scalerank") or 0))
            names.append((rank, *middle(parts), sea["name"]))
    return land, lakes, names


# The fewest land rings, lake rings and names that the sources can have and still be themselves.
LEAST = (10_000, 500, 1_000)


def whole(land, lakes, names):
    """Fails on sources that read as near nothing, as after a change of their format."""
    for found, least, what in zip((land, lakes, names), LEAST, ("land", "lake", "name")):
        if len(found) < least:
            raise SystemExit(f"only {len(found)} {what} entries, expected {least} or more")


def main(arguments=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("out", type=pathlib.Path)
    parser.add_argument("--from", dest="folder", type=pathlib.Path)
    asked = parser.parse_args(arguments)
    with tempfile.TemporaryDirectory() as scratch:
        folder = asked.folder or pathlib.Path(scratch)
        folder.mkdir(parents=True, exist_ok=True)
        sources(folder)
        made = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d")
        land, lakes, names = read(folder)
    whole(land, lakes, names)
    data = build(land, lakes, names, made)
    asked.out.parent.mkdir(parents=True, exist_ok=True)
    asked.out.write_bytes(data)
    print(f"{asked.out}: {len(data)} bytes, made {made}")


if __name__ == "__main__":
    main()
