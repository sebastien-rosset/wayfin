#!/usr/bin/env python3
"""Writes two small FlatBuffers files in the layout of Open Waters' database, schema
`schemas/database.fbs` of openwatersio/slackwater-database (MIT). Usage: make_tcdb.py TIDE_DATABASE,
a checkout of that repository."""

import json
import pathlib
import struct
import sys


class Table:
    def __init__(self, *fields):
        self.fields = fields  # by field number: None, (format, value) or an object


class Vector:
    def __init__(self, items, form=None):
        self.items, self.form = list(items), form


def write(out, node):
    """Appends a node and then what it refers to; gives where it is."""
    if isinstance(node, str):
        at = len(out)
        data = node.encode()
        out += struct.pack("<I", len(data)) + data + b"\0"
        return at
    later = []
    if isinstance(node, Vector):
        at = len(out)
        out += struct.pack("<I", len(node.items))
        for item in node.items:
            if node.form:
                out += struct.pack("<" + node.form, *item)
            else:
                later.append((len(out), item))
                out += b"\0\0\0\0"
    else:
        offsets, body = [], bytearray(4)
        for field in node.fields:
            if field is None:
                offsets.append(0)
                continue
            offsets.append(len(body))
            if isinstance(field, tuple):
                body += struct.pack("<" + field[0], field[1])
            else:
                later.append((len(body), field))
                body += b"\0\0\0\0"
        vtable = len(out)
        out += struct.pack(f"<{2 + len(offsets)}H", 4 + 2 * len(offsets), len(body), *offsets)
        at = len(out)
        struct.pack_into("<i", body, 0, at - vtable)
        out += body
        later = [(at + place, child) for place, child in later]
    for place, child in later:
        struct.pack_into("<I", out, place, write(out, child) - place)
    return at


def database(stations, version=1):
    names = []
    datums = ["MSL", "LAT", "MLLW"]

    def name(text):
        if text not in names:
            names.append(text)
        return names.index(text)

    def definition(text, coefficients, members=(), aliases=()):
        return Table(
            ("H", name(text)),
            ("d", 0.0),
            None if coefficients is None else Vector([(c,) for c in coefficients], "b"),
            Vector([(name(m), f) for m, f in members], "Hf"),
            Vector([(name(a),) for a in aliases], "H"),
        )

    # Lines as the database defines them: Doodson numbers and quarter turns.
    definitions = [
        definition("MA2", [2, 0, -1, 0, 0, 0, 0]),
        definition("MB2", [2, 0, 1, 0, 0, 0, 0]),
        definition("LAMBDA2", [2, 1, -2, 1, 0, 0, -2], [("M2", 1.0)], ["LAM2"]),
        definition("3N2", [2, -1, 0, 0, 0, 0, 1], [("N2", 1.0)]),
        definition("S6", None, [("S2", 3.0)]),
        definition("M1", [1, 0, 0, 1, 0, 0, -1]),
    ]
    tables = []
    for s in stations:
        tables.append(
            Table(
                s["id"],
                s["name"],
                ("B", s.get("kind", 0)),
                ("B", s.get("type", 0)),
                ("d", s["latitude"]),
                ("d", s["longitude"]),
                None, None, None, None, None,
                ("B", s.get("accepted", 1)),
                None,
                Vector(
                    [(name(c["name"]), c["amplitude"], c["phase"]) for c in s["constituents"]],
                    "Hff",
                ),
                Vector([(datums.index(n), v) for n, v in s["datums"].items()], "Hf"),
                None,
                s["chart_datum"],
                None, None, None, None,
                Table(s["source"], None, None, None, None, None),
                Table("x", None, None, ("B", s.get("commercial", 1))),
                None,
                s["attribution"],
            )
        )
    root = Table(
        "test",
        Vector(tables),
        None,
        None,
        None,
        None,
        ("H", version),
        Vector(definitions),
    )
    # The names are known only now: the root is written with them.
    root.fields = (root.fields[0], root.fields[1], Vector(names), Vector(datums)) + root.fields[4:]
    out = bytearray(8)
    at = write(out, root)
    struct.pack_into("<I4s", out, 0, at, b"TCDB")
    return bytes(out)


def real(checkout, path, identifier, **over):
    data = json.loads((checkout / "data" / path).read_text())
    return {
        "id": identifier,
        "name": data["name"],
        "latitude": data["latitude"],
        "longitude": data["longitude"],
        "constituents": data["harmonic_constituents"],
        "datums": {k: v for k, v in data["datums"].items() if k in ("MSL", "LAT", "MLLW")},
        "chart_datum": data["chart_datum"],
        "source": data["source"]["name"],
        "attribution": f"{data['source']['name']}, CC BY 4.0, modified",
        **over,
    }


def main():
    checkout = pathlib.Path(sys.argv[1])
    here = pathlib.Path(__file__).parent
    newlyn = real(checkout, "ticon/newlyn-new-gbr-bodc.json", "ticon/newlyn")
    seattle = next((checkout / "data" / "ticon").glob("*9447130-usa-noaa.json")).name
    seattle = real(checkout, "ticon/" + seattle, "ticon/seattle", chart_datum="MLLW")
    skipped = [
        {**newlyn, "id": "noaa/1", "source": "US National Oceanic and Atmospheric Administration"},
        {**newlyn, "id": "ticon/non-commercial", "commercial": 0},
        {**newlyn, "id": "ticon/rejected", "accepted": 0},
        {**newlyn, "id": "ticon/subordinate", "type": 1},
        {**newlyn, "id": "noaa/current", "kind": 1},
        {**newlyn, "id": "chs/none", "constituents": []},
    ]
    (here / "stations.tcdb").write_bytes(database([newlyn, seattle, *skipped]))
    (here / "newer.tcdb").write_bytes(database([newlyn], version=2))


if __name__ == "__main__":
    main()
