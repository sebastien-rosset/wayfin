"""Tests for the J1939 database of tools/gen_pgn_tables.py (SPEC-0176 criteria 1, 2 and 7)."""

import copy
import unittest

from test_gen_pgn_tables import SHA, database, gen, row

SOURCE = {"kind": "public-reference", "reference": "https://example.org/manual.pdf", "date": "2026-12-27"}


def field(ident: str, offset: int, bits: int, **more) -> dict:
    return {"Id": ident, "Name": ident.title(), "FieldType": "NUMBER", "BitOffset": offset, "BitLength": bits, **more}


def reserved(offset: int, bits: int, ident: str = "reserved") -> dict:
    return {"Id": ident, "Name": "Reserved", "FieldType": "RESERVED", "BitOffset": offset, "BitLength": bits}


def nmea() -> dict:
    return database(row(127000, "known", "Known", Fields=[field("a", 0, 8, Unit="V")]))


def j1939(*rows, **more) -> dict:
    taken = rows or (
        row(65000, "engine", "Engine", Length=8, Fields=[
            field("temp", 0, 16, Unit="K", Resolution=0.03125, Offset=0.15, RangeMin=0.15, RangeMax=2048.025,
                  UnknownValue=65535, OutOfRangeValue=65534, ReservedValue=65533),
            reserved(16, 48),
        ]),
    )
    return {**database(*taken), "Protocol": "j1939", **more}


def filled(*fields, pgn: int = 65000, ident: str = "engine") -> dict:
    return {
        "definitions": [],
        "corrections": [],
        "fields": [{"pgn": pgn, "definition": ident, "fields": list(fields), "source": dict(SOURCE)}],
    }


class TakenTests(unittest.TestCase):
    def test_a_definition_whose_number_the_nmea_2000_database_lacks_is_taken(self):
        out = gen.take_j1939(nmea(), j1939())
        self.assertIn(65000, [e["PGN"] for e in out["PGNs"]])

    def test_a_number_the_nmea_2000_database_defines_and_a_fallback_are_left(self):
        theirs = j1939(
            row(127000, "other", "Other", Fields=[field("z", 0, 8)]),
            row(65280, "range", "Range", Fallback=True, Fields=[field("data", 0, 8)]),
        )
        out = gen.take_j1939(nmea(), theirs)
        self.assertEqual([e["Id"] for e in out["PGNs"] if not e.get("Fallback")], ["known"])

    def test_only_the_names_that_are_used_are_added(self):
        theirs = j1939(
            row(65000, "engine", "Engine", Fields=[field("lamp", 0, 2, FieldType="LOOKUP", LookupEnumeration="LAMP")]),
            LookupEnumerations=[
                {"Name": "LAMP", "MaxValue": 3, "EnumValues": [{"Name": "Off", "Value": 0}]},
                {"Name": "UNUSED", "MaxValue": 3, "EnumValues": []},
            ],
        )
        names = [e["Name"] for e in gen.take_j1939(nmea(), theirs)["LookupEnumerations"]]
        self.assertEqual(names, ["LAMP"])

    def test_a_name_table_with_other_contents_fails(self):
        first = {"Name": "LAMP", "MaxValue": 3, "EnumValues": [{"Name": "Off", "Value": 0}]}
        second = {"Name": "LAMP", "MaxValue": 3, "EnumValues": [{"Name": "On", "Value": 0}]}
        theirs = j1939(
            row(65000, "engine", "Engine", Fields=[field("lamp", 0, 2, FieldType="LOOKUP", LookupEnumeration="LAMP")]),
            LookupEnumerations=[second],
        )
        with self.assertRaises(gen.GeneratorError):
            gen.take_j1939({**nmea(), "LookupEnumerations": [first]}, theirs)

    def test_a_database_of_another_protocol_fails(self):
        with self.assertRaises(gen.GeneratorError):
            gen.take_j1939(nmea(), {**j1939(), "Protocol": "nmea2000"})

    def test_the_databases_given_are_not_changed(self):
        ours, theirs = nmea(), j1939()
        before = copy.deepcopy((ours, theirs))
        gen.take_j1939(ours, theirs)
        self.assertEqual((ours, theirs), before)

    def test_the_top_byte_from_fb_up_is_outside_the_range(self):
        out = gen.take_j1939(nmea(), j1939())
        temp = next(e for e in out["PGNs"] if e["PGN"] == 65000)["Fields"][0]
        self.assertEqual(temp["RangeMax"], 0xFAFF * 0.03125 + 0.15)
        self.assertEqual(temp["UnknownValue"], 0xFFFF)
        self.assertEqual(temp["OutOfRangeValue"], 0xFE00)
        self.assertEqual(temp["ReservedValue"], 0xFB00)


class FilledTests(unittest.TestCase):
    def merged(self, supplement: dict) -> list:
        out = gen.merge(gen.take_j1939(nmea(), j1939()), supplement)
        return next(e for e in out["PGNs"] if e["PGN"] == 65000)["Fields"]

    def test_a_field_takes_reserved_bits_and_the_rest_stays_reserved(self):
        fields = self.merged(filled(field("cab", 24, 16, Unit="K")))
        self.assertEqual(
            [(f["FieldType"], f["BitOffset"], f["BitLength"]) for f in fields],
            [("NUMBER", 0, 16), ("RESERVED", 16, 8), ("NUMBER", 24, 16), ("RESERVED", 40, 24)],
        )
        self.assertEqual(len({f["Id"] for f in fields}), len(fields))

    def test_a_filled_field_keeps_its_source_in_the_tables(self):
        out = gen.merge(gen.take_j1939(nmea(), j1939()), filled(field("cab", 16, 16, Unit="K")))
        self.assertIn("// supplement: public-reference", gen.render_fields(out, SHA, "cd" * 32))

    def test_a_field_outside_the_reserved_bits_fails(self):
        for bad in (field("cab", 8, 16), field("cab", 56, 16)):
            with self.assertRaises(gen.GeneratorError):
                self.merged(filled(bad))

    def test_two_fields_on_the_same_bits_fail(self):
        with self.assertRaises(gen.GeneratorError):
            self.merged(filled(field("cab", 16, 16), field("road", 24, 16)))

    def test_a_definition_of_the_nmea_2000_database_cannot_be_filled(self):
        with self.assertRaises(gen.GeneratorError):
            self.merged(filled(field("cab", 16, 8), pgn=127000, ident="known"))

    def test_an_entry_without_a_source_fails(self):
        supplement = filled(field("cab", 16, 16))
        del supplement["fields"][0]["source"]
        with self.assertRaises(gen.GeneratorError):
            self.merged(supplement)


class VendoredTests(unittest.TestCase):
    def test_the_vendored_databases_give_the_39_definitions(self):
        data, _ = gen.load(gen.SOURCE, gen.SUPPLEMENT, gen.J1939_SOURCE)
        taken = [e for e in data["PGNs"] if e.get(gen.J1939_MARK)]
        self.assertEqual(len(taken), 39)


if __name__ == "__main__":
    unittest.main()
