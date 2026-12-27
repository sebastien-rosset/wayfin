"""Tests for repeating sets inside repeating sets in tools/gen_pgn_tables.py (SPEC-0177 criterion 1)."""

import unittest

from test_gen_pgn_tables import SHA, database, gen, row


def field(ident: str, order: int, offset: int, bits: int) -> dict:
    return {"Id": ident, "Name": ident.title(), "Order": order, "FieldType": "NUMBER", "BitOffset": offset,
            "BitLength": bits}


def nested(**more) -> dict:
    """A count, then that many records of a length and a value, any number of times."""
    keys = {
        "RepeatingFieldSet1StartField": 1,
        "RepeatingFieldSet1Size": 3,
        "RepeatingFieldSet2StartField": 2,
        "RepeatingFieldSet2Size": 2,
        "RepeatingFieldSet2CountField": 1,
        "RepeatingFieldSet2Parent": 1,
        **more,
    }
    return row(130000, "dump", "Dump", Fields=[
        field("count", 1, 0, 16), field("length", 2, 16, 8), field("value", 3, 24, 32),
    ], **{key: value for key, value in keys.items() if value is not None})


def generate(entry: dict) -> str:
    return gen.render_fields(database(entry), SHA)


class NestedTests(unittest.TestCase):
    def test_a_set_inside_a_set_gets_a_table(self):
        out = generate(nested())
        self.assertNotIn("second repeating set", out)
        self.assertIn(
            "repeat: Some(Repeat { start_field: 1, size: 3, count_field: None, "
            "inner: Some(&Repeat { start_field: 2, size: 2, count_field: Some(1), inner: None }) })",
            out,
        )

    def test_an_inner_set_that_is_not_the_end_of_the_outer_one_fails(self):
        with self.assertRaises(gen.GeneratorError):
            generate(nested(RepeatingFieldSet2Size=1))

    def test_an_inner_set_without_a_count_before_it_fails(self):
        for count in (None, 2):
            with self.assertRaises(gen.GeneratorError):
                generate(nested(RepeatingFieldSet2CountField=count))

    def test_a_third_level_fails(self):
        with self.assertRaises(gen.GeneratorError):
            generate(nested(RepeatingFieldSet3Size=1))

    def test_a_counted_outer_set_fails(self):
        entry = nested(RepeatingFieldSet1StartField=2, RepeatingFieldSet1CountField=1,
                       RepeatingFieldSet2StartField=3, RepeatingFieldSet2CountField=2)
        entry["Fields"] = [field("tables", 1, 0, 8), field("count", 2, 8, 16), field("length", 3, 24, 8),
                           field("value", 4, 32, 32)]
        with self.assertRaises(gen.GeneratorError):
            generate(entry)

    def test_two_sets_that_are_not_nested_are_still_left_out(self):
        self.assertIn("130000 dump: second repeating set", generate(nested(RepeatingFieldSet2Parent=None)))


if __name__ == "__main__":
    unittest.main()
