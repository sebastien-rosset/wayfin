"""A small reader for S-57 ENC cells (ISO 8211), used only to check the third-party test data.

It reads feature records (object class, attributes) and finds where a feature is, from the first
node of its first edge. It is not a chart reader: no portrayal, no full geometry, no updates. The
engine's own chart code does not use it. Attribute and object codes are from S-57 edition 3.1,
Appendix A: object class 11 is BRIDGE, attribute 181 is VERCLR (vertical clearance, in metres).
"""

import struct

FT, UT = 0x1E, 0x1F  # field terminator, unit terminator

BRIDGE = 11
VERCLR = 181


def records(data):
    """Yield (leader identifier, {tag: [field bytes, ...]}) for every ISO 8211 record in data."""
    pos, n = 0, len(data)
    while pos + 24 <= n:
        leader = data[pos:pos + 24]
        length = int(leader[0:5]) or n - pos
        base = int(leader[12:17])
        sz_len, sz_pos, _, sz_tag = (int(chr(c)) for c in leader[20:24])
        rec = data[pos:pos + length]
        end = rec.index(bytes([FT]), 24)
        entry = sz_tag + sz_len + sz_pos
        fields = {}
        for i in range(24, end, entry):
            tag = rec[i:i + sz_tag].decode("ascii")
            ln = int(rec[i + sz_tag:i + sz_tag + sz_len])
            ps = int(rec[i + sz_tag + sz_len:i + entry])
            fields.setdefault(tag, []).append(rec[base + ps:base + ps + ln].rstrip(bytes([FT])))
        yield leader[6:7].decode("ascii"), fields
        pos += length


def _attributes(fields):
    attrs = {}
    for raw in fields.get("ATTF", []):
        i = 0
        while i + 2 <= len(raw):
            code = struct.unpack("<H", raw[i:i + 2])[0]
            j = raw.find(bytes([UT]), i + 2)
            j = len(raw) if j < 0 else j
            attrs[code] = raw[i + 2:j].decode("latin-1")
            i = j + 1
    return attrs


def _vectors(data):
    """Return ({(rcnm, rcid): (lon, lat)}, {edge key: [node keys]}) from the vector records."""
    points, edges, comf = {}, {}, 10_000_000
    for kind, fields in records(data):
        if kind != "D":
            continue
        if "DSPM" in fields and len(fields["DSPM"][0]) >= 20:
            comf = struct.unpack("<I", fields["DSPM"][0][16:20])[0]
        if "VRID" not in fields:
            continue
        key = struct.unpack("<BI", fields["VRID"][0][:5])
        for raw in fields.get("SG2D", []):
            if len(raw) >= 8:
                y, x = struct.unpack("<ii", raw[:8])
                points[key] = (x / comf, y / comf)
                break
        for raw in fields.get("VRPT", []):
            for i in range(0, len(raw) - 8, 9):
                edges.setdefault(key, []).append(struct.unpack("<BI", raw[i:i + 5]))
    return points, edges


def features(data):
    """Yield dicts {objl, attrs, position} for each feature record. position is (lon, lat) or None."""
    points, edges = _vectors(data)
    for kind, fields in records(data):
        if kind != "D" or "FRID" not in fields:
            continue
        objl = struct.unpack("<H", fields["FRID"][0][7:9])[0]
        position = None
        for raw in fields.get("FSPT", []):
            for i in range(0, len(raw) - 7, 8):
                key = struct.unpack("<BI", raw[i:i + 5])
                position = next((points[k] for k in [key, *edges.get(key, [])] if k in points), None)
                if position:
                    break
            if position:
                break
        yield {"objl": objl, "attrs": _attributes(fields), "position": position}
