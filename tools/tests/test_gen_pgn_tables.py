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


def lat_lon_row(**more) -> dict:
    fields = [
        {"Order": 1, "Id": "latitude", "Name": "Latitude", "FieldType": "NUMBER", "BitLength": 32,
         "BitOffset": 0, "Signed": True, "Resolution": 1e-07, "Unit": "deg", "UnknownValue": 2147483647,
         "OutOfRangeValue": 2147483646, "ReservedValue": 2147483645},
        {"Order": 2, "Id": "longitude", "Name": "Longitude", "FieldType": "NUMBER", "BitLength": 32,
         "BitOffset": 32, "Signed": True, "Resolution": 1e-07, "Unit": "deg", "UnknownValue": 2147483647,
         "OutOfRangeValue": 2147483646, "ReservedValue": 2147483645},
    ]
    r = row(129025, "positionRapidUpdate", "Position, Rapid Update", Priority=2, Length=8)
    r["Fields"] = fields
    r.update(more)
    return r


def simple_field(order: int, ident: str, kind: str, offset: int, bits: int, **more) -> dict:
    return {"Order": order, "Id": ident, "Name": ident.title(), "FieldType": kind, "BitLength": bits,
            "BitOffset": offset, "Resolution": 1, **more}


def fields_of(*fields: dict, **more) -> dict:
    r = row(65000, "someMessage", "Some message", MinLength=1)
    r["Fields"] = list(fields)
    r.update(more)
    return r


class FieldsRenderTests(unittest.TestCase):
    def setUp(self):
        self.out = gen.render_fields(database(lat_lon_row()), SHA)

    def test_the_header_names_the_source_and_keeps_the_notice(self):
        self.assertIn("GENERATED", self.out)
        self.assertIn("9.9.9", self.out)
        self.assertIn(SHA, self.out)
        self.assertIn("Apache License", self.out)
        self.assertIn("tools/gen_pgn_tables.py", self.out)

    def test_a_field_has_everything_the_reader_needs(self):
        self.assertIn(
            'FieldInfo { id: "latitude", name: "Latitude", kind: Number, bit_offset: 0, bit_length: 32, '
            'signed: true, resolution: 1e-07, offset: 0.0, unit: "deg", match_value: None, '
            "unknown: Some(2147483647), out_of_range: Some(2147483646), reserved: Some(2147483645), range: None, names: Names::Unnamed },",
            self.out,
        )
        self.assertIn("bit_offset: 32, bit_length: 32", self.out)

    def test_a_field_with_a_stated_range_has_it(self):
        r = fields_of(simple_field(1, "a", "NUMBER", 0, 8, RangeMin=-90, RangeMax=90))
        self.assertIn("range: Some((-90.0, 90.0)),", gen.render_fields(database(r), SHA))

    def test_a_range_stated_at_one_end_only_is_open_at_the_other(self):
        r = fields_of(simple_field(1, "a", "NUMBER", 0, 8, RangeMax=1.5))
        self.assertIn("range: Some((f64::NEG_INFINITY, 1.5)),", gen.render_fields(database(r), SHA))

    def test_the_definition_points_at_its_fields(self):
        self.assertIn("static F0: [FieldInfo; 2] = [", self.out)
        self.assertIn(
            'Definition { pgn: 129025, id: "positionRapidUpdate", fields: &F0, repeat: None },', self.out
        )
        self.assertIn("pub(super) static DEFINITIONS: [Definition; 1] = [", self.out)

    def test_the_tables_are_not_formatted_by_rustfmt_and_the_file_ends_with_one_newline(self):
        self.assertGreaterEqual(self.out.count("#[rustfmt::skip]"), 2)
        self.assertTrue(self.out.endswith("];\n"))
        self.assertFalse(self.out.endswith("\n\n"))

    def test_the_output_is_the_same_each_time(self):
        self.assertEqual(self.out, gen.render_fields(database(lat_lon_row()), SHA))

    def test_definitions_are_sorted_by_number_and_keep_the_databases_order_within_one(self):
        a = fields_of(simple_field(1, "a", "NUMBER", 0, 8), Id="first")
        b = fields_of(simple_field(1, "b", "NUMBER", 0, 8), Id="second")
        c = dict(lat_lon_row())
        out = gen.render_fields(database(a, c, b), SHA)
        order = [out.index(x) for x in ('pgn: 65000, id: "first"', 'pgn: 65000, id: "second"', "pgn: 129025")]
        self.assertEqual(order, sorted(order))
        self.assertIn("static F2: [FieldInfo; 2]", out)

    def test_a_match_value_and_a_missing_special_value_are_kept(self):
        r = fields_of(
            simple_field(1, "code", "LOOKUP", 0, 8, Match=2),
            simple_field(2, "other", "LOOKUP", 8, 8),
        )
        out = gen.render_fields(database(r), SHA)
        self.assertIn("match_value: Some(2)", out)
        self.assertIn("unknown: None, out_of_range: None, reserved: None", out)

    def test_every_field_type_maps_to_its_variant(self):
        kinds = {
            "NUMBER": "Number", "LOOKUP": "Lookup", "INDIRECT_LOOKUP": "IndirectLookup", "BITLOOKUP": "BitLookup",
            "RESERVED": "Reserved", "SPARE": "Spare", "BINARY": "Binary", "STRING_FIX": "StringFix",
            "TIME": "Time", "DATE": "Date", "MMSI": "Mmsi", "DURATION": "Duration", "FLOAT": "Float",
            "PGN": "Pgn", "ADDRESS": "Address", "ISO_NAME": "IsoName", "DECIMAL": "Decimal",
            "STRING_LAU": "StringLau", "STRING_LZ": "StringLz",
        }
        for kind, variant in kinds.items():
            out = gen.render_fields(database(fields_of(simple_field(1, "x", kind, 0, 8))), SHA)
            self.assertIn(f"kind: {variant},", out, kind)

    def test_a_field_without_a_resolution_or_unit_gets_neutral_values(self):
        f = simple_field(1, "name", "STRING_FIX", 0, 64)
        del f["Resolution"]
        out = gen.render_fields(database(fields_of(f)), SHA)
        self.assertIn('resolution: 1.0, offset: 0.0, unit: ""', out)

    def test_an_offset_is_kept(self):
        out = gen.render_fields(database(fields_of(simple_field(1, "t", "NUMBER", 0, 16, Offset=-273.15))), SHA)
        self.assertIn("offset: -273.15,", out)

    def test_a_repeating_set_is_written_with_its_count_field(self):
        r = fields_of(
            simple_field(1, "count", "NUMBER", 0, 8),
            simple_field(2, "item", "NUMBER", 8, 8),
            RepeatingFieldSet1Size=1, RepeatingFieldSet1StartField=2, RepeatingFieldSet1CountField=1,
        )
        out = gen.render_fields(database(r), SHA)
        self.assertIn("repeat: Some(Repeat { start_field: 2, size: 1, count_field: Some(1), inner: None })", out)

    def test_a_repeating_set_without_a_count_field(self):
        r = fields_of(
            simple_field(1, "code", "NUMBER", 0, 8),
            simple_field(2, "item", "NUMBER", 8, 24),
            RepeatingFieldSet1Size=1, RepeatingFieldSet1StartField=2,
        )
        out = gen.render_fields(database(r), SHA)
        self.assertIn("repeat: Some(Repeat { start_field: 2, size: 1, count_field: None, inner: None })", out)

    def test_names_are_escaped(self):
        f = simple_field(1, "x", "NUMBER", 0, 8)
        f["Name"] = 'He said "caf\u00e9"'
        out = gen.render_fields(database(fields_of(f)), SHA)
        self.assertIn('name: "He said \\"caf\\u{e9}\\""', out)


def string_field(order: int, ident: str, kind: str = "STRING_LAU", **more) -> dict:
    """A string field as the database has it: no bit length, and an offset only while the layout is fixed."""
    return {"Order": order, "Id": ident, "Name": ident.title(), "FieldType": kind, "BitLengthVariable": True,
            "Resolution": 1, **more}


class StringFieldTests(unittest.TestCase):
    """SPEC-0042 criterion 1."""

    def render(self, *fields: dict, **more) -> str:
        return gen.render_fields(database(fields_of(*fields, **more)), SHA)

    def test_a_definition_with_a_string_is_included_with_its_kind(self):
        for kind, variant in (("STRING_LAU", "StringLau"), ("STRING_LZ", "StringLz")):
            out = self.render(string_field(1, "s", kind, BitOffset=0))
            self.assertIn("[Definition; 1]", out, kind)
            self.assertIn(f"kind: {variant}, bit_offset: 0, bit_length: 0,", out, kind)

    def test_the_fields_before_the_first_string_keep_their_offsets_and_those_after_have_none(self):
        out = self.render(
            simple_field(1, "a", "NUMBER", 0, 8),
            simple_field(2, "b", "NUMBER", 8, 16),
            string_field(3, "s", BitOffset=24),
            simple_field(4, "c", "NUMBER", 0, 8, BitOffset=None),
        )
        lines = [l for l in out.splitlines() if l.startswith("    FieldInfo")]
        self.assertEqual(len(lines), 4)
        self.assertIn("bit_offset: 0, bit_length: 8,", lines[0])
        self.assertIn("bit_offset: 8, bit_length: 16,", lines[1])
        self.assertIn("kind: StringLau, bit_offset: 24, bit_length: 0,", lines[2])
        self.assertIn("kind: Number, bit_offset: 0, bit_length: 8,", lines[3])

    def test_a_fixed_field_before_a_string_still_has_its_offset_checked(self):
        with self.assertRaises(gen.GeneratorError):
            self.render(simple_field(1, "a", "NUMBER", 4, 8), string_field(2, "s", BitOffset=12))

    def test_a_repeating_set_with_a_string_is_included(self):
        out = self.render(
            simple_field(1, "count", "NUMBER", 0, 8),
            simple_field(2, "id", "NUMBER", 8, 16),
            string_field(3, "name", BitOffset=24),
            RepeatingFieldSet1Size=2, RepeatingFieldSet1StartField=2, RepeatingFieldSet1CountField=1,
        )
        self.assertIn("[Definition; 1]", out)
        self.assertIn("repeat: Some(Repeat { start_field: 2, size: 2, count_field: Some(1), inner: None })", out)

    def test_a_string_with_a_condition_is_still_left_out(self):
        out = gen.render_fields(database(fields_of(string_field(1, "s", BitOffset=0, Condition="x"))), SHA)
        self.assertIn("[Definition; 0]", out)
        self.assertIn("condition", out)

    def test_a_string_beside_another_unreadable_type_is_left_out_with_that_reason(self):
        out = gen.render_fields(database(fields_of(string_field(1, "s", BitOffset=0),
                                                     simple_field(2, "k", "VARIABLE", 0, 8))), SHA)
        self.assertIn("[Definition; 0]", out)
        self.assertIn("VARIABLE", out)
        self.assertNotIn("STRING_LAU,", out.split("static")[0].split("65000 someMessage")[-1])

    def test_the_output_is_the_same_each_time(self):
        a = self.render(simple_field(1, "a", "NUMBER", 0, 8), string_field(2, "s", BitOffset=8))
        b = self.render(simple_field(1, "a", "NUMBER", 0, 8), string_field(2, "s", BitOffset=8))
        self.assertEqual(a, b)


class LookupNameTests(unittest.TestCase):
    """SPEC-0083 criterion 5: the name tables."""

    def db(self, *fields):
        entry = row(127250, "vesselHeading", "Vessel Heading")
        entry["Fields"] = [dict(f) for f in fields]
        d = database(entry)
        d["LookupEnumerations"] = [
            {"Name": "REF", "EnumValues": [{"Name": "Magnetic", "Value": 1}, {"Name": "True", "Value": 0}]}
        ]
        d["LookupBitEnumerations"] = [{"Name": "ALARMS", "EnumBitValues": [{"Name": 'Too "hot"', "Bit": 2}]}]
        d["LookupIndirectEnumerations"] = [
            {"Name": "FUNCTION", "EnumValues": [{"Name": "Diagnostic", "Value1": 10, "Value2": 130}]}
        ]
        return d

    def field(self, ident, kind, offset, **more):
        return {"Id": ident, "Name": ident, "FieldType": kind, "BitOffset": offset, "BitLength": 8, **more}

    def test_a_table_is_written_once_sorted_and_shared(self):
        out = gen.render_fields(
            self.db(
                self.field("a", "LOOKUP", 0, LookupEnumeration="REF"),
                self.field("b", "LOOKUP", 8, LookupEnumeration="REF"),
                self.field("c", "NUMBER", 16),
            ),
            SHA,
        )
        self.assertEqual(out.count('[(0, "True"), (1, "Magnetic")]'), 1)
        self.assertEqual(out.count("names: Names::Values(&"), 2)
        self.assertEqual(out.count("names: Names::Unnamed"), 1)

    def test_bits_and_indirect_lookups(self):
        out = gen.render_fields(
            self.db(
                self.field("class", "LOOKUP", 0, LookupEnumeration="REF"),
                self.field("alarms", "BITLOOKUP", 8, LookupBitEnumeration="ALARMS"),
                self.field(
                    "function",
                    "INDIRECT_LOOKUP",
                    16,
                    LookupIndirectEnumeration="FUNCTION",
                    LookupIndirectEnumerationFieldOrder=1,
                ),
            ),
            SHA,
        )
        self.assertIn('[(2, "Too \\"hot\\"")]', out)
        self.assertIn('[((10, 130), "Diagnostic")]', out)
        self.assertIn("names: Names::Indirect { by: 1, names: &", out)

    def test_a_table_the_database_does_not_have_is_refused(self):
        with self.assertRaisesRegex(gen.GeneratorError, "NOPE"):
            gen.render_fields(self.db(self.field("a", "LOOKUP", 0, LookupEnumeration="NOPE")), SHA)

    def test_an_indirect_lookup_that_points_to_no_field_is_refused(self):
        for order in (None, 0, 2):
            more = {"LookupIndirectEnumeration": "FUNCTION"}
            if order is not None:
                more["LookupIndirectEnumerationFieldOrder"] = order
            with self.assertRaisesRegex(gen.GeneratorError, "function", msg=order):
                gen.render_fields(self.db(self.field("function", "INDIRECT_LOOKUP", 0, **more)), SHA)


def counted_binary(length_field: int) -> dict:
    data = simple_field(2, "data", "BINARY", 16, 0, BitLengthVariable=True, BitLengthField=length_field)
    del data["BitLength"]
    return fields_of(simple_field(1, "numberOfBitsInBinaryDataField", "NUMBER", 0, 16), data)


def key_value_database(*fields: dict, table=None) -> dict:
    db = database(fields_of(*fields))
    db["LookupFieldTypeEnumerations"] = [{"Name": "KEYS", "EnumFieldTypeValues": table or [
        {"name": "Speed", "value": 7, "FieldType": "NUMBER", "Signed": False, "Bits": "16",
         "Resolution": 0.01, "Unit": "m/s"},
    ]}]
    return db


def key_field(order: int = 1) -> dict:
    return simple_field(order, "key", "DYNAMIC_FIELD_KEY", 0, 16, LookupFieldTypeEnumeration="KEYS")


def value_field(order: int = 2) -> dict:
    f = simple_field(order, "value", "DYNAMIC_FIELD_VALUE", 16, 0, BitLengthVariable=True)
    del f["BitLength"]
    return f


class VariableFieldTests(unittest.TestCase):
    """SPEC-0091 criterion 1."""

    def test_a_binary_field_counted_by_the_field_before_is_included(self):
        out = gen.render_fields(database(counted_binary(1)), SHA)
        self.assertIn("[Definition; 1]", out)
        self.assertIn('id: "data", name: "Data", kind: Binary, bit_offset: 16, bit_length: 0', out)

    def test_a_binary_field_counted_by_another_field_is_left_out(self):
        out = gen.render_fields(database(counted_binary(7)), SHA)
        self.assertIn("[Definition; 0]", out)

    def test_a_binary_field_counted_in_an_unstated_unit_is_left_out(self):
        r = counted_binary(1)
        r["Fields"][0]["Id"] = "count"
        out = gen.render_fields(database(r), SHA)
        self.assertIn("[Definition; 0]", out)
        self.assertIn("unit that is not stated", out)

    def test_the_one_count_known_to_count_bytes_says_so(self):
        r = counted_binary(1)
        r["PGN"], r["Id"] = 130820, "fusionSiriusxmPresets"
        r["Fields"][0]["Id"] = "count"
        out = gen.render_fields(database(r), SHA)
        self.assertIn("[Definition; 1]", out)
        self.assertIn('kind: Binary, bit_offset: 16, bit_length: 0, signed: false, resolution: 8.0', out)

    def test_bytes_between_a_length_and_its_value_must_be_the_ones_the_database_says(self):
        length = simple_field(1, "length", "DYNAMIC_FIELD_LENGTH", 0, 8, DynamicFieldLengthOverhead=2)
        kind = simple_field(2, "type", "NUMBER", 8, 8)
        value = value_field(3)
        with self.assertRaisesRegex(gen.GeneratorError, "between the length"):
            gen.render_fields(key_value_database(length, kind, value), SHA)

    def test_a_key_and_its_value_are_included_with_the_table_of_types(self):
        out = gen.render_fields(key_value_database(key_field(), value_field()), SHA)
        self.assertIn("[Definition; 1]", out)
        self.assertIn("kind: DynamicKey", out)
        self.assertIn("kind: DynamicValue", out)
        self.assertIn("names: Names::Keys(&", out)
        self.assertIn('id: "value", name: "Speed", kind: Number', out)
        self.assertIn('bit_length: 16, signed: false, resolution: 0.01, offset: 0.0, unit: "m/s"', out)

    def test_a_value_with_neither_a_key_nor_a_length_before_it_fails(self):
        with self.assertRaisesRegex(gen.GeneratorError, "key or a length"):
            gen.render_fields(key_value_database(value_field(1)), SHA)

    def test_a_value_with_a_length_and_no_key_is_included(self):
        length = simple_field(1, "length", "DYNAMIC_FIELD_LENGTH", 0, 16)
        out = gen.render_fields(key_value_database(length, value_field()), SHA)
        self.assertIn("[Definition; 1]", out)

    def test_a_key_without_a_table_fails(self):
        key = key_field()
        key["LookupFieldTypeEnumeration"] = "NONE"
        with self.assertRaisesRegex(gen.GeneratorError, "NONE"):
            gen.render_fields(key_value_database(key, value_field()), SHA)

    def test_a_repeating_set_followed_by_a_field_needs_a_string_and_a_count(self):
        r = fields_of(
            simple_field(1, "count", "NUMBER", 0, 8),
            string_field(2, "s", BitOffset=8),
            simple_field(3, "b", "NUMBER", 0, 8),
            RepeatingFieldSet1Size=1, RepeatingFieldSet1StartField=2, RepeatingFieldSet1CountField=1,
        )
        out = gen.render_fields(database(r), SHA)
        self.assertIn("[Definition; 1]", out)
        del r["RepeatingFieldSet1CountField"]
        out = gen.render_fields(database(r), SHA)
        self.assertIn("repeating set that is not last", out)


class LeftOutTests(unittest.TestCase):
    def left_out(self, r: dict) -> str:
        out = gen.render_fields(database(r), SHA)
        self.assertIn("[Definition; 0]", out)
        return out

    def test_a_definition_without_fields_is_listed_with_its_reason(self):
        out = self.left_out(row(65001, "noFields", "No fields"))
        self.assertIn("65001 noFields: no fields", out)

    def test_every_type_that_waits_for_160_is_left_out(self):
        for kind in ("FIELD_INDEX", "VARIABLE"):
            out = self.left_out(fields_of(simple_field(1, "x", kind, 0, 8)))
            self.assertIn(kind, out)

    def test_a_field_without_a_length_is_left_out(self):
        f = simple_field(1, "x", "NUMBER", 0, 8)
        del f["BitLength"]
        out = self.left_out(fields_of(f))
        self.assertIn("no bit length", out)

    def test_a_variable_length_field_is_left_out(self):
        out = self.left_out(fields_of(simple_field(1, "x", "NUMBER", 0, 8, BitLengthVariable=True)))
        self.assertIn("variable length", out)

    def test_a_condition_is_left_out(self):
        out = self.left_out(fields_of(simple_field(1, "x", "NUMBER", 0, 8, Condition="other")))
        self.assertIn("condition", out)

    def test_a_repeating_set_that_is_not_last_is_left_out(self):
        r = fields_of(
            simple_field(1, "a", "NUMBER", 0, 8),
            simple_field(2, "b", "NUMBER", 8, 8),
            simple_field(3, "c", "NUMBER", 16, 8),
            RepeatingFieldSet1Size=1, RepeatingFieldSet1StartField=2,
        )
        self.assertIn("repeating set", self.left_out(r))

    def test_a_second_repeating_set_is_left_out(self):
        r = fields_of(
            simple_field(1, "a", "NUMBER", 0, 8),
            simple_field(2, "b", "NUMBER", 8, 8),
            RepeatingFieldSet1Size=1, RepeatingFieldSet1StartField=2,
            RepeatingFieldSet2Size=1, RepeatingFieldSet2StartField=3,
        )
        self.assertIn("repeating set", self.left_out(r))

    def test_the_listing_is_in_the_order_of_the_numbers(self):
        a = row(65002, "second", "Second")
        b = row(65001, "first", "First")
        out = gen.render_fields(database(a, b), SHA)
        self.assertLess(out.index("65001 first"), out.index("65002 second"))


class FieldsRefusalTests(unittest.TestCase):
    def refuse(self, *fields: dict, text: str, **more):
        with self.assertRaises(gen.GeneratorError) as caught:
            gen.render_fields(database(fields_of(*fields, **more)), SHA)
        self.assertIn(text, str(caught.exception))
        self.assertIn("65000", str(caught.exception))

    def test_an_unknown_field_type_is_refused(self):
        self.refuse(simple_field(1, "odd", "WIBBLE", 0, 8), text="WIBBLE")

    def test_the_field_is_named(self):
        self.refuse(simple_field(1, "odd", "WIBBLE", 0, 8), text="odd")

    def test_a_bit_length_of_zero_is_refused(self):
        self.refuse(simple_field(1, "x", "NUMBER", 0, 0), text="bit length")

    def test_a_gap_is_refused(self):
        self.refuse(simple_field(1, "a", "NUMBER", 0, 8), simple_field(2, "b", "NUMBER", 16, 8), text="b")

    def test_an_overlap_is_refused(self):
        self.refuse(simple_field(1, "a", "NUMBER", 0, 8), simple_field(2, "b", "NUMBER", 4, 8), text="b")

    def test_a_field_that_does_not_start_at_zero_is_refused(self):
        self.refuse(simple_field(1, "a", "NUMBER", 8, 8), text="a")

    def test_a_field_past_the_fixed_length_is_refused(self):
        r = fields_of(simple_field(1, "a", "NUMBER", 0, 16))
        del r["MinLength"]
        r["Length"] = 1
        with self.assertRaises(gen.GeneratorError):
            gen.render_fields(database(r), SHA)

    def test_a_field_ending_exactly_at_the_fixed_length_is_accepted(self):
        r = fields_of(simple_field(1, "a", "NUMBER", 0, 16))
        del r["MinLength"]
        r["Length"] = 2
        self.assertIn("[Definition; 1]", gen.render_fields(database(r), SHA))

    def test_a_resolution_that_is_not_positive_is_refused(self):
        for bad in (0, -1.0, float("inf"), float("nan")):
            with self.subTest(bad=bad):
                self.refuse(simple_field(1, "a", "NUMBER", 0, 8, Resolution=bad), text="resolution")

    def test_a_special_value_that_does_not_fit_63_bits_is_refused(self):
        self.refuse(simple_field(1, "a", "NUMBER", 0, 64, UnknownValue=2 ** 63), text="UnknownValue")


class FieldsFileTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.source = pathlib.Path(self.tmp.name, "canboat.json")
        self.source.write_text(json.dumps(database(lat_lon_row())), encoding="utf-8")
        self.output = pathlib.Path(self.tmp.name, "catalogue.rs")
        self.fields = pathlib.Path(self.tmp.name, "fields.rs")

    def test_the_fields_file_is_written_next_to_the_catalogue(self):
        self.assertEqual(gen.main([], source=self.source, output=self.output), 0)
        text = self.fields.read_text(encoding="utf-8")
        self.assertIn("positionRapidUpdate", text)
        self.assertIn(hashlib_sha(self.source), text)

    def test_check_passes_on_files_it_wrote(self):
        gen.main([], source=self.source, output=self.output)
        self.assertEqual(gen.main(["--check"], source=self.source, output=self.output), 0)

    def test_check_fails_on_a_changed_fields_file_and_does_not_touch_it(self):
        gen.main([], source=self.source, output=self.output)
        self.fields.write_text("// edited\n", encoding="utf-8")
        self.assertEqual(gen.main(["--check"], source=self.source, output=self.output), 1)
        self.assertEqual(self.fields.read_text(encoding="utf-8"), "// edited\n")

    def test_check_fails_on_a_missing_fields_file_and_does_not_create_it(self):
        gen.main([], source=self.source, output=self.output)
        self.fields.unlink()
        self.assertEqual(gen.main(["--check"], source=self.source, output=self.output), 1)
        self.assertFalse(self.fields.exists())

    def test_a_refused_database_writes_neither_file(self):
        bad = database(fields_of(simple_field(1, "odd", "WIBBLE", 0, 8)))
        self.source.write_text(json.dumps(bad), encoding="utf-8")
        self.assertEqual(gen.main([], source=self.source, output=self.output), 1)
        self.assertFalse(self.output.exists())
        self.assertFalse(self.fields.exists())


def hashlib_sha(path: pathlib.Path) -> str:
    import hashlib

    return hashlib.sha256(path.read_bytes()).hexdigest()


class CheckedInFieldsTests(unittest.TestCase):
    def test_the_checked_in_fields_are_current(self):
        self.assertTrue(gen.FIELDS_OUTPUT.is_file())
        self.assertEqual(gen.main(["--check"]), 0)

    def test_the_vendored_database_has_the_counts_the_spec_gives(self):
        db = json.loads(gen.SOURCE.read_text(encoding="utf-8"))
        out = gen.render_fields(db, SHA)
        self.assertIn("[Definition; 647]", out)
        self.assertEqual(out.count("\n    FieldInfo {"), 5343)


class CheckedInTests(unittest.TestCase):
    """Criterion 5: the file in the repository is what the generator makes from the vendored data."""

    def test_the_checked_in_catalogue_is_current(self):
        self.assertEqual(gen.main(["--check"]), 0)

    def test_the_vendored_data_is_the_pinned_one(self):
        manifest = json.loads((ROOT / "third-party-data" / "sources.json").read_text(encoding="utf-8"))
        entry = next(e for e in manifest["sources"] if e["id"] == "canboat-pgn-database")
        self.assertIn("/v10.2.0/", entry["files"][0]["url"])
        self.assertEqual(gen.SOURCE.parent.as_posix(), (ROOT / entry["dest"]).as_posix())


class OffsetSignTests(unittest.TestCase):
    """SPEC-0127 Decision 1."""

    def test_a_field_whose_unknown_does_not_fit_a_signed_number_is_unsigned(self) -> None:
        excess = {"Signed": True, "Offset": -2000000000, "UnknownValue": 4294967295}
        self.assertFalse(gen.is_signed(excess, 32))

    def test_a_signed_field_stays_signed(self) -> None:
        self.assertTrue(gen.is_signed({"Signed": True, "UnknownValue": 32767}, 16))
        self.assertTrue(gen.is_signed({"Signed": True}, 16))
        self.assertFalse(gen.is_signed({"Signed": False, "UnknownValue": 65535}, 16))


class GroupFunctionTests(unittest.TestCase):
    """SPEC-0093 criterion 1."""

    def group(self, **extra):
        return fields_of(
            simple_field(1, "pgn", "PGN", 0, 24),
            simple_field(2, "manufacturerCode", "NUMBER", 24, 11, Condition="PGNIsProprietary"),
            simple_field(3, "parameter", "FIELD_INDEX", 35, 8),
            {"Order": 4, "Id": "value", "Name": "Value", "FieldType": "VARIABLE", "BitLengthVariable": True},
            **extra,
        )

    def test_a_definition_that_names_a_pgn_is_included_with_two_sets_and_a_condition(self):
        out = gen.render_fields(database(self.group(
            RepeatingFieldSet1Size=1, RepeatingFieldSet1StartField=3, RepeatingFieldSet1CountField=1,
            RepeatingFieldSet2Size=1, RepeatingFieldSet2StartField=4, RepeatingFieldSet2CountField=1,
        )), SHA)
        self.assertIn("[Definition; 1]", out)
        self.assertIn("kind: FieldIndex", out)
        self.assertIn("kind: Variable", out)
        self.assertIn("repeat: None", out)

    def test_another_condition_is_still_left_out(self):
        row = self.group()
        row["Fields"][1]["Condition"] = "other"
        out = gen.render_fields(database(row), SHA)
        self.assertIn("[Definition; 0]", out)


if __name__ == "__main__":
    unittest.main()
