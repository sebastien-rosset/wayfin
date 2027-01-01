"""SPEC-0286, criterion 1."""

import importlib.util
import pathlib
import struct
import unittest
import zlib

PATH = pathlib.Path(__file__).resolve().parents[1] / "build_world_map.py"
SPEC = importlib.util.spec_from_file_location("build_world_map", PATH)
tool = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tool)


def square(west, south, side):
    east, north = west + side, south + side
    return [(west, south), (west, north), (east, north), (east, south), (west, south)]


def directory(data):
    """The levels and tiles of a built file, and its names."""
    at = len(tool.MAGIC)
    texts = []
    for _ in range(2):
        length = struct.unpack_from("<H", data, at)[0]
        texts.append(data[at + 2 : at + 2 + length].decode())
        at += 2 + length
    levels = data[at]
    at += 1 + 3 * levels
    named, count = struct.unpack_from("<II", data, at)
    at += 8
    tiles = [struct.unpack_from("<BBHHI", data, at + 10 * n) for n in range(count)]
    at += 10 * count
    names = zlib.decompress(data[at : at + named]).decode()
    return texts, tiles, names, len(data) - at - named


class BuildWorldMap(unittest.TestCase):
    def test_a_ring_is_cut_along_the_grid(self):
        parts = dict(tool.tiled(square(-1, -1, 2), 90))
        self.assertEqual(sorted(parts), [(1, 0), (1, 1), (2, 0), (2, 1)])
        for (x, y), part in parts.items():
            west, south = x * 90 - 180, y * 90 - 90
            for longitude, latitude in part:
                self.assertTrue(west <= longitude <= west + 90)
                self.assertTrue(south <= latitude <= south + 90)

    def test_a_coast_is_simplified_and_specks_are_left_out(self):
        bumpy = [(0, 0), (0.001, 2.5), (0, 5), (5, 5), (5, 0), (0, 0)]
        self.assertEqual(len(tool.simplified(bumpy, 0.05)), 5)
        self.assertEqual(tool.simplified(bumpy, 0.0), bumpy)
        self.assertIsNone(tool.simplified(square(0, 0, 0.001), 0.05))

    # SPEC-0286, criterion 1
    def test_the_file_has_each_level_its_names_and_its_credit(self):
        data = tool.build(
            [square(1, 1, 2)],
            [square(1.5, 1.5, 0.5)],
            [(7, -122.9, 47.0, "Olympia"), (0, -122.3, 47.6, "Seattle")],
            "2027-01-01",
        )
        (made, credit), tiles, names, rest = directory(data)
        self.assertEqual(made, "2027-01-01")
        self.assertIn("OpenStreetMap", credit)
        self.assertEqual({(level, layer) for level, layer, *_ in tiles},
                         {(level, layer) for level in range(3) for layer in range(2)})
        self.assertEqual(rest, sum(length for *_, length in tiles))
        self.assertTrue(names.startswith("0\t-122.3000\t47.6000\tSeattle\n"))
        # A speck is in the finest level only, and a ring across the grid is cut there.
        data = tool.build([square(0, 0, 0.001), square(-1, 1, 2)], [], [], "2027-01-01")
        _, tiles, _, _ = directory(data)
        self.assertEqual(len([t for t in tiles if t[0] == 0]), 2)

    def test_a_sea_cut_at_180_is_named_on_one_side(self):
        longitude, latitude = tool.middle([square(160, 20, 20), square(-180, 20, 10)])
        self.assertEqual((longitude, latitude), (170, 30))

    def test_sources_that_read_as_near_nothing_are_refused(self):
        with self.assertRaises(SystemExit):
            tool.whole([], [], [])

    def test_mercator_metres_are_degrees(self):
        [(longitude, latitude)] = tool.from_mercator([(20037508.342789244, 0)])
        self.assertAlmostEqual(longitude, 180.0)
        self.assertAlmostEqual(latitude, 0.0)


if __name__ == "__main__":
    unittest.main()
