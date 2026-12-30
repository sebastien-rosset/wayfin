#!/usr/bin/env python3
"""Cut small GRIB2 files from published forecasts, and write what ecCodes reads in each (SPEC-0219).

Needs `pip install eccodes`. Run: python3 make.py. It overwrites the *.grib2 and *.expected files
beside it. The run used is pinned by RUN; the services keep old runs for a limited time.
"""

import json
import pathlib
import urllib.request
import zlib

import eccodes as ec

RUN = "20261229"
HERE = pathlib.Path(__file__).resolve().parent
GFS = f"https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.{RUN}/00/"
ECMWF = f"https://storage.googleapis.com/ecmwf-open-data/{RUN}/00z/ifs/0p25/"
# A box on the coast of California: sea and land, so waves have missing points.
COAST = (39.0, 36.0, -124.0, -121.0)


def get(url, start=None, end=None):
    request = urllib.request.Request(url, headers={"User-Agent": "generic-client"})
    if start is not None:
        request.add_header("Range", f"bytes={start}-{end}")
    with urllib.request.urlopen(request, timeout=60) as answer:
        return answer.read()


def gfs(path, key):
    lines = get(GFS + path + ".idx").decode().splitlines()
    at = next(i for i, line in enumerate(lines) if key in line)
    start, end = (int(lines[i].split(":")[1]) for i in (at, at + 1))
    return get(GFS + path, start, end - 1)


def ecmwf(stream, param):
    base = f"{ECMWF}{stream}/{RUN}000000-24h-{stream}-fc"
    for line in get(base + ".index").decode().splitlines():
        entry = json.loads(line)
        if entry.get("param") == param:
            return get(base + ".grib2", entry["_offset"], entry["_offset"] + entry["_length"] - 1)
    raise KeyError(param)


def cut(message, box, packing=None):
    """The part of a global 0.25 degree field inside `box` (north, south, west, east)."""
    north, south, west, east = box
    source = ec.codes_new_from_message(message)
    ni, nj = ec.codes_get(source, "Ni"), ec.codes_get(source, "Nj")
    first = ec.codes_get(source, "longitudeOfFirstGridPointInDegrees")
    ec.codes_set(source, "missingValue", 1e20)
    values = ec.codes_get_values(source)
    step = 0.25
    rows = range(round((90 - north) / step), round((90 - south) / step) + 1)
    columns = [round(((west + k * step - first) % 360) / step) % ni
               for k in range(round((east - west) / step) + 1)]
    assert rows.stop <= nj
    part = [values[j * ni + i] for j in rows for i in columns]
    out = ec.codes_clone(source)
    ec.codes_set(out, "Ni", len(columns))
    ec.codes_set(out, "Nj", len(rows))
    ec.codes_set(out, "latitudeOfFirstGridPointInDegrees", north)
    ec.codes_set(out, "latitudeOfLastGridPointInDegrees", south)
    ec.codes_set(out, "longitudeOfFirstGridPointInDegrees", west % 360)
    ec.codes_set(out, "longitudeOfLastGridPointInDegrees", east % 360)
    if packing:
        ec.codes_set(out, "packingType", packing)
    if any(v > 1e19 for v in part):
        ec.codes_set(out, "bitmapPresent", 1)
    ec.codes_set(out, "missingValue", 1e20)
    ec.codes_set_values(out, part)
    return ec.codes_get_message(out)


def rescan(message, i_negative, j_positive):
    """The same field written in another scan order."""
    handle = ec.codes_new_from_message(message)
    ni, nj = ec.codes_get(handle, "Ni"), ec.codes_get(handle, "Nj")
    ec.codes_set(handle, "missingValue", 1e20)
    values = ec.codes_get_values(handle)
    rows = [list(values[j * ni:(j + 1) * ni]) for j in range(nj)]
    keys = ("latitudeOfFirstGridPointInDegrees", "latitudeOfLastGridPointInDegrees",
            "longitudeOfFirstGridPointInDegrees", "longitudeOfLastGridPointInDegrees")
    lat1, lat2, lon1, lon2 = (ec.codes_get(handle, key) for key in keys)
    if j_positive:
        rows.reverse()
        lat1, lat2 = lat2, lat1
        ec.codes_set(handle, "jScansPositively", 1)
    if i_negative:
        rows = [row[::-1] for row in rows]
        lon1, lon2 = lon2, lon1
        ec.codes_set(handle, "iScansNegatively", 1)
    for key, value in zip(keys, (lat1, lat2, lon1, lon2)):
        ec.codes_set(handle, key, value)
    ec.codes_set_values(handle, [v for row in rows for v in row])
    return ec.codes_get_message(handle)


def as_png(message):
    """A simple-packed message packed again as PNG (template 5.41), which the ecCodes wheel
    cannot write but reads. The packed integers, reference value and scales stay as they are."""
    sections, at = [], 16
    while at < len(message) - 4:
        length = int.from_bytes(message[at:at + 4], "big")
        sections.append(message[at:at + length])
        at += length
    five = next(s for s in sections if s[4] == 5)
    columns = next(int.from_bytes(s[30:34], "big") for s in sections if s[4] == 3)
    count, bits = int.from_bytes(five[5:9], "big"), five[19]
    packed = int.from_bytes(next(s for s in sections if s[4] == 7)[5:], "big")
    total = (len(next(s for s in sections if s[4] == 7)) - 5) * 8
    numbers = [(packed >> (total - (k + 1) * bits)) & ((1 << bits) - 1) for k in range(count)]
    raw = b"".join(b"\0" + b"".join(n.to_bytes(2, "big") for n in numbers[k:k + columns])
                   for k in range(0, count, columns))

    def chunk(kind, body):
        return (len(body).to_bytes(4, "big") + kind + body
                + zlib.crc32(kind + body).to_bytes(4, "big"))

    header = columns.to_bytes(4, "big") + (count // columns).to_bytes(4, "big") + bytes([16, 0, 0, 0, 0])
    png = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 9))
           + chunk(b"IEND", b""))
    new = []
    for s in sections:
        if s[4] == 5:
            s = s[:9] + (41).to_bytes(2, "big") + s[11:19] + bytes([16]) + s[20:21]
        elif s[4] == 7:
            s = (len(png) + 5).to_bytes(4, "big") + b"\x07" + png
        new.append(s)
    body = b"".join(new) + b"7777"
    return message[:8] + (16 + len(body)).to_bytes(8, "big") + body


def with_keys(message, **keys):
    handle = ec.codes_new_from_message(message)
    for key, value in keys.items():
        ec.codes_set(handle, key, value)
    return ec.codes_get_message(handle)


def expected(message):
    """One block per message: its identity, then one `latitude longitude value` line a point."""
    handle = ec.codes_new_from_message(message)
    ec.codes_set(handle, "missingValue", 1e20)

    def key(name):
        return ec.codes_get(handle, name) if ec.codes_is_defined(handle, name) else "-"

    head = ["message"]
    for name in ("discipline", "parameterCategory", "parameterNumber",
                 "productDefinitionTemplateNumber", "packingType", "dataDate", "dataTime",
                 "validityDate", "validityTime", "stepRange", "generatingProcessIdentifier",
                 "perturbationNumber"):
        head.append(f"{name}={key(name)}")
    head.append(f"centre={ec.codes_get(handle, 'centre', int)}")
    lines = [" ".join(head)]
    iterator = ec.codes_grib_iterator_new(handle, 0)
    while True:
        point = ec.codes_grib_iterator_next(iterator)
        if not point:
            break
        lat, lon, value = point
        lines.append(f"{lat:.6f} {lon:.6f} {'missing' if value > 1e19 else repr(float(value))}")
    return "\n".join(lines) + "\n"


def write(name, messages):
    (HERE / f"{name}.grib2").write_bytes(b"".join(messages))
    (HERE / f"{name}.expected").write_text("".join(expected(m) for m in messages))


def main():
    atmos = f"atmos/gfs.t00z.pgrb2.0p25.f024"
    wave = f"wave/gridded/gfswave.t00z.global.0p25.f024.grib2"
    u = gfs(atmos, ":UGRD:10 m above")
    v = gfs(atmos, ":VGRD:10 m above")
    write("gfs-atmos", [cut(m, COAST) for m in (
        u, v, gfs(atmos, ":GUST:surface"), gfs(atmos, ":PRMSL:"))])
    write("gfs-wave", [cut(gfs(wave, key), COAST) for key in (
        ":HTSGW:surface", ":PERPW:surface", ":DIRPW:surface")])
    write("ecmwf-atmos", [cut(ecmwf("oper", p), COAST) for p in ("10u", "10v", "msl", "10fg")])
    write("ecmwf-wave", [cut(ecmwf("wave", p), COAST) for p in ("swh", "mwd", "mwp", "pp1d")])
    for packing, name in (("grid_simple", "simple"), ("grid_complex", "complex")):
        write(f"packing-{name}", [cut(u, COAST, packing), cut(v, COAST, packing)])
    base = cut(u, COAST, "grid_simple")
    north = cut(v, COAST, "grid_simple")
    write("packing-png", [as_png(base), as_png(north)])
    for name, order in (("south-up", (False, True)), ("east-west", (True, False)),
                        ("both", (True, True))):
        write(f"scan-{name}", [rescan(base, *order), rescan(north, *order)])
    # Across the antimeridian, and from 180 degrees.
    across = (10.0, 8.0, 178.0, 182.0)
    write("antimeridian", [cut(u, across, "grid_simple"), cut(v, across, "grid_simple")])
    write("member", [with_keys(m, productDefinitionTemplateNumber=1, perturbationNumber=3)
                     for m in (base, north)])
    # One wind component without the other.
    write("lone-u", [base])
    # A quantity the engine does not read (temperature), between two that it does.
    temperature = cut(gfs(atmos, ":TMP:2 m above"), COAST, "grid_simple")
    write("with-temperature", [base, temperature, north])
    lambert = ec.codes_grib_new_from_samples("GRIB2")
    ec.codes_set(lambert, "gridType", "lambert")
    ec.codes_set(lambert, "discipline", 0)
    ec.codes_set(lambert, "parameterCategory", 3)
    ec.codes_set(lambert, "parameterNumber", 1)
    ec.codes_set(lambert, "typeOfFirstFixedSurface", 101)
    (HERE / "lambert.grib2").write_bytes(ec.codes_get_message(lambert))
    old = ec.codes_grib_new_from_samples("GRIB1")
    (HERE / "edition1.grib").write_bytes(ec.codes_get_message(old))


if __name__ == "__main__":
    main()
