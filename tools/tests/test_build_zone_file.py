"""SPEC-0155 criterion 16: the builder writes what `crates/timezones` reads."""

import gzip
import io
import json
import pathlib
import sys
import tempfile
import unittest
import zipfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))

import build_zone_file as builder  # noqa: E402

FIXTURE = pathlib.Path(__file__).resolve().parents[2] / "crates/timezones/tests/data/tiny.tzf"


def tzif(offset, name):
    """The smallest TZif of a fixed offset: version 1 and 2 blocks, then the footer."""
    block = b"TZif2" + bytes(15) + bytes(16)
    block += (1).to_bytes(4, "big") + len(name + "\0").to_bytes(4, "big")
    block += offset.to_bytes(4, "big", signed=True) + bytes(2) + name.encode() + b"\0"
    hours = -offset // 3600
    return block + block + f"\n{name}{hours}\n".encode()


def square(west, south, east, north):
    return [[west, south], [east, south], [east, north], [west, north], [west, south]]


def sources(directory):
    features = [
        {
            "properties": {"tzid": "Test/East"},
            "geometry": {"type": "Polygon", "coordinates": [square(0, 0, 10, 10), square(4, 4, 6, 6)]},
        },
        {
            "properties": {"tzid": "Test/Island"},
            "geometry": {"type": "MultiPolygon", "coordinates": [[square(4, 4, 6, 6)]]},
        },
    ]
    map_zip = directory / "map.zip"
    with zipfile.ZipFile(map_zip, "w") as archive:
        archive.writestr("combined.json", json.dumps({"features": features}))
    wheel = directory / "rules.whl"
    rules = {"Test/East": tzif(7200, "EAS"), "Test/Island": tzif(10800, "ISL"), "Test/Alias": tzif(7200, "EAS")}
    with zipfile.ZipFile(wheel, "w") as archive:
        archive.writestr("tzdata/__init__.py", 'IANA_VERSION = "2026z"\n')
        archive.writestr("tzdata/zones", "\n".join(rules))
        for name, data in rules.items():
            archive.writestr("tzdata/zoneinfo/" + name, data)
    return map_zip, wheel


class BuildTest(unittest.TestCase):
    def build(self):
        with tempfile.TemporaryDirectory() as directory:
            map_zip, wheel = sources(pathlib.Path(directory))
            return builder.build(map_zip, "2026y", wheel, 1000)

    def test_the_committed_fixture_is_what_the_builder_writes(self):
        self.assertEqual(gzip.decompress(self.build()), gzip.decompress(FIXTURE.read_bytes()))

    def test_it_names_the_releases_and_the_licence(self):
        content = gzip.decompress(self.build())
        for expected in (b"TZFILE", b"2026z", b"2026y", b"ODbL", b"Test/Alias"):
            self.assertIn(expected, content)

    def test_a_zone_of_the_map_that_the_rules_lack_is_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            directory = pathlib.Path(directory)
            map_zip, wheel = sources(directory)
            with zipfile.ZipFile(map_zip, "w") as archive:
                feature = {
                    "properties": {"tzid": "Test/Nowhere"},
                    "geometry": {"type": "Polygon", "coordinates": [square(0, 0, 1, 1)]},
                }
                archive.writestr("combined.json", json.dumps({"features": [feature]}))
            with self.assertRaises(SystemExit):
                builder.build(map_zip, "2026y", wheel, 1000)

    def test_a_simplified_outline_keeps_its_corners_and_drops_the_points_on_its_sides(self):
        ring = [[0, 0], [0.5, 0.000001], [1, 0], [1, 1], [0, 1], [0, 0]]
        self.assertEqual(builder.simplify(ring), [[0, 0], [1, 0], [1, 1], [0, 1], [0, 0]])


if __name__ == "__main__":
    unittest.main()
