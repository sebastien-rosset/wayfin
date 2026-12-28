"""Tests for the definition supplement of tools/gen_pgn_tables.py (SPEC-0057 criteria 1 to 7)."""

import contextlib
import copy
import io
import json
import pathlib
import tempfile
import unittest

from test_gen_pgn_tables import SHA, database, gen, row

SOURCE = {"kind": "capture", "reference": "Acme Widget 2, firmware 1.0", "date": "2026-12-22"}


def field(ident: str, offset: int, bits: int, **more) -> dict:
    return {"Id": ident, "Name": ident.title(), "FieldType": "NUMBER", "BitOffset": offset, "BitLength": bits, **more}


def known() -> dict:
    """A database with one readable definition, one with a match value and one that is left out."""
    return database(
        row(127000, "known", "Known", Priority=2, Length=8, Fields=[field("a", 0, 8, Unit="V", Resolution=0.1), field("b", 8, 8, Unit="K"), field("c", 16, 8, Unit="%"), field("d", 24, 8, Unit="A")]),
        row(130816, "maker", "Maker", "Fast", Fields=[field("manufacturerCode", 0, 11, Match=1), field("x", 11, 5)]),
        row(127001, "unread", "Unread", Fields=[{"Id": "v", "Name": "V", "FieldType": "VARIABLE"}]),
    )


def definition(pgn: int = 127999, ident: str = "ours", **more) -> dict:
    return {
        "PGN": pgn,
        "Id": ident,
        "Description": "Ours",
        "Type": "Single",
        "Priority": 6,
        "Length": 8,
        "Complete": True,
        "Fields": [field("level", 0, 16, Unit="%", Resolution=0.5)],
        "source": dict(SOURCE),
        **more,
    }


def correction(key: str = "Unit", was="V", now="A", **more) -> dict:
    return {"pgn": 127000, "definition": "known", "field": "a", "key": key, "was": was, "now": now, "source": dict(SOURCE), **more}


def supplement(definitions=(), corrections=()) -> dict:
    return {"definitions": list(definitions), "corrections": list(corrections)}


def merged(sup: dict, db: dict = None):
    out = gen.merge(db or known(), sup)
    return gen.render(out, SHA, "cd" * 32), gen.render_fields(out, SHA, "cd" * 32)


class EmptyTests(unittest.TestCase):
    def test_an_empty_supplement_changes_nothing(self):
        out = gen.merge(known(), supplement())
        self.assertEqual(gen.render(out, SHA), gen.render(known(), SHA))
        self.assertEqual(gen.render_fields(out, SHA), gen.render_fields(known(), SHA))

    def test_merging_does_not_change_the_database_given(self):
        db = known()
        before = copy.deepcopy(db)
        gen.merge(db, supplement([definition()], [correction()]))
        self.assertEqual(db, before)


class AdditionTests(unittest.TestCase):
    def test_a_definition_is_in_both_tables_with_its_source(self):
        catalogue, fields = merged(supplement([definition()]))
        self.assertIn('pgn: 127999, id: "ours", description: "Ours", transmission: Single, priority: Some(6)', catalogue)
        self.assertIn('Definition { pgn: 127999, id: "ours"', fields)
        for text in (catalogue, fields):
            self.assertIn("// supplement: capture, Acme Widget 2, firmware 1.0 (2026-12-22)", text)
            self.assertIn("data/nmea2000/supplement.json, SHA-256 " + "cd" * 32, text)

    def test_a_match_value_that_differs_tells_two_definitions_apart(self):
        ours = definition(130816, "other", Type="Fast", Fields=[field("manufacturerCode", 0, 11, Match=2)])
        catalogue, _ = merged(supplement([ours]))
        self.assertIn('id: "other"', catalogue)


class LookupTests(unittest.TestCase):
    """A supplement's field may use a table of names that the database has."""

    def database(self) -> dict:
        db = known()
        db["LookupEnumerations"] = [{"Name": "SIDE", "EnumValues": [{"Name": "Port", "Value": 2}]}]
        return db

    def test_a_field_takes_the_names_of_a_table_of_the_database(self):
        ours = definition(Fields=[field("side", 0, 8, FieldType="LOOKUP", LookupEnumeration="SIDE")])
        _, fields = merged(supplement([ours]), self.database())
        row = next(line for line in fields.splitlines() if 'FieldInfo { id: "side"' in line)
        self.assertIn("names: Names::Values(", row)
        self.assertIn('(2, "Port")', fields)

    def test_a_table_the_database_does_not_have_is_refused(self):
        ours = definition(Fields=[field("side", 0, 8, FieldType="LOOKUP", LookupEnumeration="NONE_SUCH")])
        with self.assertRaisesRegex(gen.GeneratorError, "no table 'NONE_SUCH'"):
            merged(supplement([ours]), self.database())


class CorrectionTests(unittest.TestCase):
    def row_of(self, fields: str, ident: str) -> str:
        return next(line for line in fields.splitlines() if f'FieldInfo {{ id: "{ident}"' in line)

    def test_each_key_can_be_corrected(self):
        for key, was, now, expected in [
            ("Unit", "V", "A", 'unit: "A"'),
            ("Resolution", 0.1, 0.5, "resolution: 0.5"),
            ("Offset", None, 3, "offset: 3.0"),
            ("Signed", None, True, "signed: true"),
            ("Name", "A", "Amps", 'name: "Amps"'),
        ]:
            with self.subTest(key=key):
                _, fields = merged(supplement(corrections=[correction(key, was, now)]))
                self.assertIn(expected, self.row_of(fields, "a"))
                self.assertIn("// supplement: capture, Acme Widget 2", fields)

    def test_a_range_can_be_corrected_and_stated(self):
        for key, expected in [("RangeMin", "range: Some((2.0, f64::INFINITY))"), ("RangeMax", "range: Some((f64::NEG_INFINITY, 2.0))")]:
            with self.subTest(key=key):
                _, fields = merged(supplement(corrections=[correction(key, None, 2)]))
                self.assertIn(expected, self.row_of(fields, "a"))
        ours = definition(Fields=[field("level", 0, 16, RangeMin=0, RangeMax=100)])
        _, fields = merged(supplement([ours]))
        self.assertIn("range: Some((0.0, 100.0))", self.row_of(fields, "level"))

    def test_a_unit_can_be_removed(self):
        _, fields = merged(supplement(corrections=[correction("Unit", "V", None)]))
        self.assertIn('unit: ""', self.row_of(fields, "a"))


class RefusalTests(unittest.TestCase):
    def refused(self, sup, words: str):
        with self.assertRaisesRegex(gen.GeneratorError, words):
            merged(sup)

    def test_an_entry_without_a_complete_source(self):
        for bad in (None, {}, {**SOURCE, "kind": "rumour"}, {**SOURCE, "reference": ""}, {**SOURCE, "date": "soon"}, {**SOURCE, "reference": "a\nb"}):
            with self.subTest(source=bad):
                self.refused(supplement([definition(source=bad)]), "source")
                self.refused(supplement(corrections=[correction(source=bad)]), "source")

    def test_an_unknown_or_missing_key(self):
        self.refused({**supplement(), "extra": []}, "extra")
        self.refused({"definitions": []}, "corrections")
        self.refused(supplement([definition(Colour="red")]), "Colour")
        self.refused(supplement([definition(Fields=[field("a", 0, 8, Resolutio=2)])]), "Resolutio")
        self.refused(supplement(corrections=[correction(note="x")]), "note")

    def test_a_definition_the_database_already_has(self):
        self.refused(supplement([definition(127000)]), "told apart")
        same = definition(130816, "again", Type="Fast", Fields=[field("manufacturerCode", 0, 11, Match=1)])
        self.refused(supplement([same]), "told apart")
        no_match = definition(130816, "again", Type="Fast")
        self.refused(supplement([no_match]), "told apart")

    def test_two_additions_that_cannot_be_told_apart(self):
        self.refused(supplement([definition(), definition(ident="twin")]), "told apart")

    def test_a_repeated_id(self):
        ours = definition(130816, "maker", Type="Fast", Fields=[field("manufacturerCode", 0, 11, Match=2)])
        self.refused(supplement([ours]), "id")

    def test_an_addition_is_checked_like_the_databases_own(self):
        self.refused(supplement([definition(Fields=[field("a", 4, 8)])]), "starts at bit")

    def test_a_correction_whose_target_does_not_exist(self):
        for change in ({"pgn": 1}, {"definition": "nope"}, {"field": "nope"}):
            with self.subTest(change=change):
                self.refused(supplement(corrections=[correction(**change)]), "no ")

    def test_a_correction_whose_old_value_is_not_the_databases(self):
        self.refused(supplement(corrections=[correction(was="W")]), "was")
        self.refused(supplement(corrections=[correction("Signed", False, True)]), "was")

    def test_two_corrections_of_one_key(self):
        self.refused(supplement(corrections=[correction(), correction()]), "twice")

    def test_a_key_that_cannot_be_corrected(self):
        self.refused(supplement(corrections=[correction("BitLength", 8, 16)]), "BitLength")

    def test_a_unit_the_database_uses_nowhere(self):
        self.refused(supplement(corrections=[correction(now="furlong")]), "furlong")
        self.refused(supplement([definition(Fields=[field("a", 0, 8, Unit="furlong")])]), "furlong")

    def test_a_unit_the_project_adds_is_accepted(self):
        _, fields = merged(supplement(corrections=[correction("Unit", "V", "m/s2")]))
        self.assertIn('unit: "m/s2"', fields)

    def test_a_correction_to_a_definition_that_is_left_out(self):
        self.refused(supplement(corrections=[correction("Name", "V", "W", pgn=127001, definition="unread", field="v")]), "left out")


class FileTests(unittest.TestCase):
    def run_main(self, text, *argv):
        with tempfile.TemporaryDirectory() as temp:
            root = pathlib.Path(temp)
            source, extra, out = root / "db.json", root / "supplement.json", root / "catalogue.rs"
            source.write_text(json.dumps(known()))
            if text is not None:
                extra.write_text(text)
            errors = io.StringIO()
            with contextlib.redirect_stderr(errors), contextlib.redirect_stdout(io.StringIO()):
                first = gen.main([], source, out, extra)
                if first == 0 and argv:
                    extra.write_text(json.dumps(supplement()))
                    first = gen.main(list(argv), source, out, extra)
            return first, errors.getvalue()

    def test_a_missing_file_and_bad_json_fail_with_the_reason(self):
        for text, words in ((None, "supplement.json"), ("{", "supplement.json")):
            status, errors = self.run_main(text)
            self.assertEqual(status, 1)
            self.assertIn(words, errors)

    def test_check_fails_when_the_supplement_changed(self):
        status, _ = self.run_main(json.dumps(supplement([definition()])), "--check")
        self.assertEqual(status, 1)

    def test_the_repository_has_a_supplement(self):
        data = json.loads(gen.SUPPLEMENT.read_text())
        self.assertEqual(sorted(data), ["corrections", "definitions", "fields"])


if __name__ == "__main__":
    unittest.main()
