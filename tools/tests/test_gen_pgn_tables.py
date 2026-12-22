"""Tests for tools/gen_pgn_tables.py (SPEC-0026 criteria 2 to 5)."""

import copy
import importlib.util
import json
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
SPEC = importlib.util.spec_from_file_location("gen_pgn_tables", HERE.parent / "gen_pgn_tables.py")
gen = importlib.util.module_from_spec(SPEC)
sys.modules["gen_pgn_tables"] = gen
SPEC.loader.exec_module(gen)

SHA = "ab" * 32

# The eight rows that describe a range of numbers, not a PGN, as canboat 9.2.0 has them.
FALLBACKS = [
    (59392, "0xe8000xee00StandardizedSingleFrameAddressed", "Single"),
    (61184, "0xef00ManufacturerProprietarySingleFrameAddressed", "Single"),
    (61440, "0xf0000xfeffStandardizedSingleFrameNonAddressed", "Single"),
    (65280, "0xff000xffffManufacturerProprietarySingleFrameNonAddressed", "Single"),
    (126208, "0x1ed000x1ee00StandardizedFastPacketAddressed", "Fast"),
    (126720, "0x1ef00ManufacturerProprietaryFastPacketAddressed", "Fast"),
    (126976, "0x1f0000x1feffStandardizedMixedSingleFastPacketNonAddressed", "Mixed"),
    (130816, "0x1ff000x1ffffManufacturerSpecificFastPacketNonAddressed", "Fast"),
]


def fallback(pgn: int, ident: str, kind: str) -> dict:
    return {"PGN": pgn, "Id": ident, "Description": "range", "Type": kind, "Fallback": True, "Fields": []}


def row(pgn: int, ident: str, description: str, kind: str = "Single", **more) -> dict:
    return {"PGN": pgn, "Id": ident, "Description": description, "Type": kind, "Complete": True, "Fields": [], **more}


def database(*rows: dict, fallbacks: bool = True) -> dict:
    pgns = list(rows)
    if fallbacks:
        pgns += [fallback(*f) for f in FALLBACKS]
    return {
        "Version": "9.9.9",
        "License": "Apache License Version 2.0",
        "Copyright": "CANboat version v9.9.9\n(C) 2009-2026, Somebody.\n",
        "PGNs": pgns,
    }


class RenderTests(unittest.TestCase):
    def setUp(self):
        self.db = database(
            row(129029, "gnssPositionData", "GNSS Position Data", "Fast", Priority=3, MinLength=43),
            row(129025, "positionRapidUpdate", "Position, Rapid Update", Priority=2, Length=8),
        )
        self.out = gen.render(self.db, SHA)

    def test_the_header_names_the_source_and_keeps_the_notice(self):
        head = self.out[: self.out.index("PgnInfo")]
        self.assertIn("GENERATED", head)
        self.assertIn("9.9.9", head)
        self.assertIn(SHA, head)
        self.assertIn("Apache License", head)
        self.assertIn("tools/gen_pgn_tables.py", head)

    def test_a_row_has_every_field(self):
        self.assertIn(
            'PgnInfo { pgn: 129025, id: "positionRapidUpdate", description: "Position, Rapid Update", '
            "transmission: Single, priority: Some(2), length: Some(8), min_length: None, complete: true }",
            self.out,
        )
        self.assertIn('id: "gnssPositionData"', self.out)
        self.assertIn("transmission: Fast, priority: Some(3), length: None, min_length: Some(43)", self.out)

    def test_rows_are_sorted_by_pgn_whatever_the_input_order(self):
        self.assertLess(self.out.index("pgn: 129025"), self.out.index("pgn: 129029"))

    def test_rows_of_one_number_keep_the_databases_order(self):
        db = database(row(130816, "b", "B", "Fast"), row(130816, "a", "A", "Fast"))
        out = gen.render(db, SHA)
        self.assertLess(out.index('id: "b"'), out.index('id: "a"'))

    def test_the_fallback_rows_are_not_rows(self):
        self.assertNotIn("0xe800", self.out)
        self.assertNotIn("range", self.out)
        self.assertIn("static ENTRIES: [PgnInfo; 2]", self.out)

    def test_a_missing_priority_is_none(self):
        out = gen.render(database(row(60928, "isoAddressClaim", "ISO Address Claim", Length=8)), SHA)
        self.assertIn("priority: None, length: Some(8)", out)

    def test_an_incomplete_row_says_so(self):
        out = gen.render(database(row(65240, "x", "X", "ISO", Complete=False)), SHA)
        self.assertIn("transmission: Iso", out)
        self.assertIn("complete: false }", out)

    def test_quotes_backslashes_and_unicode_are_escaped(self):
        out = gen.render(database(row(60928, "a", 'He said "hi" \\ café')), SHA)
        self.assertIn('description: "He said \\"hi\\" \\\\ caf\\u{e9}"', out)

    def test_the_output_is_the_same_each_time(self):
        self.assertEqual(self.out, gen.render(copy.deepcopy(self.db), SHA))

    def test_the_table_is_not_formatted_by_rustfmt(self):
        self.assertIn("#[rustfmt::skip]", self.out)

    def test_the_file_ends_with_one_newline(self):
        self.assertTrue(self.out.endswith("];\n"))


class RefusalTests(unittest.TestCase):
    def test_an_unknown_type_is_refused(self):
        with self.assertRaises(gen.GeneratorError) as raised:
            gen.render(database(row(60928, "a", "A", "Telepathic")), SHA)
        self.assertIn("Telepathic", str(raised.exception))

    def test_a_missing_fallback_is_refused(self):
        db = database(row(60928, "a", "A"), fallbacks=False)
        db["PGNs"] += [fallback(*f) for f in FALLBACKS[:-1]]
        with self.assertRaises(gen.GeneratorError) as raised:
            gen.render(db, SHA)
        self.assertIn("130816", str(raised.exception))

    def test_a_fallback_of_another_type_is_refused(self):
        db = database(row(60928, "a", "A"), fallbacks=False)
        db["PGNs"] += [fallback(*f) for f in FALLBACKS]
        for entry in db["PGNs"]:
            if entry.get("Fallback") and entry["PGN"] == 126208:
                entry["Type"] = "Single"
        with self.assertRaises(gen.GeneratorError) as raised:
            gen.render(db, SHA)
        self.assertIn("126208", str(raised.exception))

    def test_a_row_without_an_id_is_refused(self):
        bad = row(60928, "", "A")
        with self.assertRaises(gen.GeneratorError):
            gen.render(database(bad), SHA)

    def test_a_pgn_that_does_not_fit_18_bits_is_refused(self):
        with self.assertRaises(gen.GeneratorError):
            gen.render(database(row(0x40000, "a", "A")), SHA)


class FileTests(unittest.TestCase):
    def paths(self, tmp):
        source = pathlib.Path(tmp, "canboat.json")
        source.write_text(json.dumps(database(row(129025, "positionRapidUpdate", "Position, Rapid Update", Length=8))))
        return source, pathlib.Path(tmp, "out", "catalogue.rs")

    def test_without_check_it_writes_the_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, output = self.paths(tmp)
            self.assertEqual(gen.main([], source=source, output=output), 0)
            self.assertIn("positionRapidUpdate", output.read_text(encoding="utf-8"))

    def test_check_passes_on_a_file_it_wrote(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, output = self.paths(tmp)
            gen.main([], source=source, output=output)
            self.assertEqual(gen.main(["--check"], source=source, output=output), 0)

    def test_check_fails_on_a_changed_file_and_does_not_touch_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, output = self.paths(tmp)
            gen.main([], source=source, output=output)
            output.write_text("changed\n", encoding="utf-8")
            self.assertEqual(gen.main(["--check"], source=source, output=output), 1)
            self.assertEqual(output.read_text(encoding="utf-8"), "changed\n")

    def test_check_fails_on_a_missing_file_and_does_not_create_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, output = self.paths(tmp)
            self.assertEqual(gen.main(["--check"], source=source, output=output), 1)
            self.assertFalse(output.exists())

    def test_a_missing_source_is_an_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(gen.main([], source=pathlib.Path(tmp, "nope.json"), output=pathlib.Path(tmp, "o.rs")), 1)

    def test_an_unknown_option_is_a_usage_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, output = self.paths(tmp)
            self.assertEqual(gen.main(["--bogus"], source=source, output=output), 2)

    def test_the_hash_in_the_header_is_the_sources(self):
        import hashlib

        with tempfile.TemporaryDirectory() as tmp:
            source, output = self.paths(tmp)
            gen.main([], source=source, output=output)
            self.assertIn(hashlib.sha256(source.read_bytes()).hexdigest(), output.read_text(encoding="utf-8"))


class CheckedInTests(unittest.TestCase):
    """Criterion 5: the file in the repository is what the generator makes from the vendored data."""

    def test_the_checked_in_catalogue_is_current(self):
        self.assertEqual(gen.main(["--check"]), 0)

    def test_the_vendored_data_is_the_pinned_one(self):
        manifest = json.loads((ROOT / "third-party-data" / "sources.json").read_text(encoding="utf-8"))
        entry = next(e for e in manifest["sources"] if e["id"] == "canboat-pgn-database")
        self.assertIn("/v9.2.0/", entry["files"][0]["url"])
        self.assertEqual(gen.SOURCE.parent.as_posix(), (ROOT / entry["dest"]).as_posix())


if __name__ == "__main__":
    unittest.main()
