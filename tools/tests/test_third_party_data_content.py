"""Checks that the committed NOAA test charts hold what the reference routes need.

The reader is tested on a small cell built here. The data tests skip when the NOAA snapshot is not in
the checkout (first snapshot: see third-party-data/README.md). They check the data, not the engine.

Run: python3 -m unittest discover -s tools/tests
"""

import importlib.util
import json
import pathlib
import struct
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
SPEC = importlib.util.spec_from_file_location("s57", HERE.parent / "s57.py")
s57 = importlib.util.module_from_spec(SPEC)
sys.modules["s57"] = s57
SPEC.loader.exec_module(s57)

ENC_WA = ROOT / "third-party-data" / "noaa" / "enc-wa"
FT, UT = bytes([s57.FT]), bytes([s57.UT])


def record(leader_id, fields):
    """Build one ISO 8211 record from [(tag, bytes)] with 4-digit tags, 4-digit lengths and positions."""
    directory, area, pos = b"", b"", 0
    for tag, body in fields:
        body += FT
        directory += tag.encode() + b"%04d" % len(body) + b"%04d" % pos
        area += body
        pos += len(body)
    base = 24 + len(directory) + 1
    total = base + len(area)
    leader = b"%05d" % total + b"3" + leader_id.encode() + b"E1 09" + b"%05d" % base + b" ! " + b"4404"
    return leader + directory + FT + area


def cell(lon, lat, clearance):
    """A cell with one bridge feature at (lon, lat) whose clearance is a string, via one edge and two nodes."""
    comf = 10_000_000
    dspm = b"\x14\x01\x00\x00\x00\x02\x10\x0c" + struct.pack("<I", 12000) + b"\x01\x01\x01\x01" + struct.pack("<I", comf)
    node = lambda rcid, x, y: record("D", [("VRID", struct.pack("<BIHB", 120, rcid, 1, 1)[:8]),
                                          ("SG2D", struct.pack("<ii", round(y * comf), round(x * comf)))])
    edge = record("D", [("VRID", struct.pack("<BIHB", 130, 7, 1, 1)[:8]),
                        ("VRPT", struct.pack("<BIBBBB", 120, 1, 1, 1, 1, 0) + struct.pack("<BIBBBB", 120, 2, 1, 1, 1, 0))])
    attf = struct.pack("<H", s57.VERCLR) + clearance.encode() + UT
    feature = record("D", [("FRID", struct.pack("<BIBBHHB", 100, 5, 2, 1, s57.BRIDGE, 1, 1)),
                           ("ATTF", attf),
                           ("FSPT", struct.pack("<BIBBB", 130, 7, 1, 1, 2))])
    return (record("L", [("DSPM", dspm)]) + node(1, lon, lat) + node(2, lon + 0.001, lat) + edge + feature)


class ReaderTests(unittest.TestCase):
    def test_bridge_clearance_and_position(self):
        found = list(s57.features(cell(-122.502, 48.386, "22.8")))
        self.assertEqual(len(found), 1)
        self.assertEqual(found[0]["objl"], s57.BRIDGE)
        self.assertEqual(found[0]["attrs"][s57.VERCLR], "22.8")
        lon, lat = found[0]["position"]
        self.assertAlmostEqual(lon, -122.502, places=6)
        self.assertAlmostEqual(lat, 48.386, places=6)

    def test_empty_clearance_is_an_empty_string(self):
        self.assertEqual(next(s57.features(cell(-122.5, 48.4, "")))["attrs"][s57.VERCLR], "")


@unittest.skipUnless((ENC_WA / "FETCHED.json").is_file(), "NOAA snapshot not committed yet")
class SnapshotTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.meta = json.loads((ENC_WA / "FETCHED.json").read_text())
        cls.bridges = []  # (cell, lon, lat, clearance in metres, or None when not charted)
        for path in sorted(ENC_WA.glob("*/ENC_ROOT/*/*.000")):
            for f in s57.features(path.read_bytes()):
                if f["objl"] == s57.BRIDGE and f["position"]:
                    raw = f["attrs"].get(s57.VERCLR, "")
                    cls.bridges.append((path.stem, *f["position"], float(raw) if raw else None))

    def near(self, lon, lat, box=0.02):
        return [b for b in self.bridges if abs(b[1] - lon) < box and abs(b[2] - lat) < box]

    def test_every_listed_cell_has_a_readable_cell_file(self):
        for c in self.meta["cells"]:
            files = list(ENC_WA.glob(f"{c['name']}/ENC_ROOT/{c['name']}/{c['name']}.000"))
            self.assertEqual(len(files), 1, c["name"])
            self.assertGreater(sum(1 for _ in s57.records(files[0].read_bytes())), 10, c["name"])

    def test_bridges_are_found_with_positions(self):
        self.assertGreater(len(self.bridges), 100)

    def test_swinomish_fixed_bridge_is_about_75_ft_and_blocks_two_of_three_r4b_boats(self):
        # SPEC-0003 R4b: fixed bridge at about 22.9 m above mean high water; boats of 21, 23.5, 26.5 m.
        # The chart rounds 75 ft (22.86 m) to 22.8 m.
        for lon, lat in [(-122.502, 48.386), (-122.514, 48.455)]:
            clearances = [b[3] for b in self.near(lon, lat, 0.01) if b[3]]
            self.assertTrue(any(22.7 <= c <= 22.9 for c in clearances), (lon, lat, clearances))

    def test_deception_pass_is_charted_higher_than_the_tallest_r4b_boat(self):
        # Charted 31.6 m near (-122.645, 48.406). R4b needs it above 26.5 m, or the data no longer
        # put the boats in the classes the spec describes (SPEC-0003 criterion 26).
        clearances = [b[3] for b in self.near(-122.645, 48.407, 0.01) if b[3]]
        self.assertTrue(clearances and max(clearances) > 26.5, clearances)


if __name__ == "__main__":
    unittest.main()
