"""Tests for tools/gen_n2k_messages.py (SPEC-0128)."""

import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import gen_n2k_messages as messages  # noqa: E402
import gen_pgn_tables as tables  # noqa: E402


def entry(pgn: int, ident: str, fields: list, **more) -> dict:
    return {"PGN": pgn, "Id": ident, "Description": ident, "Fields": fields, **more}


def number(ident: str, **more) -> dict:
    return {"Id": ident, "FieldType": "NUMBER", "BitLength": 16, **more}


MAKER = {"Id": "manufacturerCode", "FieldType": "LOOKUP", "BitLength": 11, "Match": 135}


class ChoiceTests(unittest.TestCase):
    DATABASE = {"PGNs": [
        entry(65280, "mine", [MAKER, number("depth")]),
        entry(65280, "theirs", [{**MAKER, "Match": 1}, number("depth")]),
        entry(65281, "anybodys", [number("depth")]),
        entry(65282, "onlyData", [MAKER, {"Id": "data", "FieldType": "BINARY", "BitLength": 48}]),
        entry(130000, "standard", [number("depth")]),
        entry(126208, "group", [{"Id": "value", "FieldType": "VARIABLE"}]),
    ]}

    def test_a_manufacturer_chooses_its_definitions_and_no_others(self) -> None:
        chosen = messages.chosen(self.DATABASE, {"manufacturers": [135]})
        self.assertEqual([e["Id"] for e in chosen], ["mine"])

    def test_the_rest_is_every_definition_no_group_names(self) -> None:
        groups = messages.grouped(self.DATABASE, {"core": {"rest": True}, "a": {"manufacturers": [135]}})
        self.assertEqual([(n, [e["Id"] for e in es]) for n, es in groups],
                         [("a", ["mine"]), ("core", ["theirs", "standard"])])

    def test_a_number_without_a_layout_is_refused(self) -> None:
        with self.assertRaises(tables.GeneratorError):
            messages.chosen({"PGNs": []}, {"pgns": [128006]})


class LayoutTests(unittest.TestCase):
    def test_a_named_field_called_command_is_a_layout(self) -> None:
        self.assertTrue(messages.eligible(entry(61184, "a", [MAKER, number("command")])))

    def test_a_layout_that_would_lose_fields_is_refused(self) -> None:
        two = entry(130000, "a", [number("x")], RepeatingFieldSet1StartField=1, RepeatingFieldSet1Size=1,
                    RepeatingFieldSet2Size=1)
        after = entry(130000, "b", [number("x"), number("y")], RepeatingFieldSet1StartField=1,
                      RepeatingFieldSet1Size=1)
        for refused in (two, after):
            with self.assertRaises(tables.GeneratorError):
                messages.split(refused)


class FieldTests(unittest.TestCase):
    def test_each_form(self) -> None:
        self.assertEqual(messages.form(number("a")), "count")
        self.assertEqual(messages.form(number("a", Signed=True)), "signed")
        self.assertEqual(messages.form(number("a", Unit="V")), "quantity")
        self.assertEqual(messages.form(number("a", Resolution=0.5)), "quantity")
        self.assertEqual(messages.form({"Id": "a", "FieldType": "LOOKUP", "LookupEnumeration": "YES_NO"}), "flag")
        self.assertEqual(messages.form({"Id": "a", "FieldType": "LOOKUP", "LookupEnumeration": "OTHER"}), "named")

    def test_an_unknown_type_is_refused(self) -> None:
        with self.assertRaises(tables.GeneratorError):
            messages.form({"Id": "a", "FieldType": "NEW"})

    def test_names_are_rust_names(self) -> None:
        self.assertEqual(messages.snake("dcVoltageHV"), "dc_voltage_hv")
        self.assertEqual(messages.snake("type"), "type_")
        self.assertEqual(messages.pascal("1WireThing"), "Pgn1WireThing")


class CheckedInTests(unittest.TestCase):
    def test_the_checked_in_reports_are_current(self) -> None:
        self.assertEqual(messages.main(["--check"]), 0)


if __name__ == "__main__":
    unittest.main()
