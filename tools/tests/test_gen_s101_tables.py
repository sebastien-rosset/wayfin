"""Tests for tools/gen_s101_tables.py (SPEC-0202, criteria 4 and 9)."""

import json
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import gen_s101_tables as gen  # noqa: E402

CATALOGUE = b"""<catalogue>
  <simple>
    <S100_FC_SimpleAttribute><code>colour</code><valueType>enumeration</valueType>
      <listedValues><listedValue><code>1</code></listedValue><listedValue><code>2</code></listedValue></listedValues>
    </S100_FC_SimpleAttribute>
    <S100_FC_SimpleAttribute><code>name</code><valueType>text</valueType></S100_FC_SimpleAttribute>
  </simple>
  <complex>
    <S100_FC_ComplexAttribute><code>featureName</code>
      <subAttributeBinding><attribute ref="name"/></subAttributeBinding>
    </S100_FC_ComplexAttribute>
  </complex>
  <features>
    <S100_FC_FeatureType><code>Buoy</code>
      <attributeBinding><permittedValues><value>2</value></permittedValues><attribute ref="colour"/></attributeBinding>
    </S100_FC_FeatureType>
  </features>
</catalogue>"""


def rules(**changes):
    data = {
        "guidance": "a test",
        "catalogue": {"edition": "0", "sha256": ""},
        "classes": [[1, "BOY", "Buoy"], [2, "OLD", None, "gone"]],
        "attributes": [[75, "COLOUR", "colour"], [116, "OBJNAM", "featureName.name"]],
        "types": [],
        "values": {},
        "features": [],
        "topmarks": {"carried_by": ["Buoy"], "daymark_on": []},
    }
    data.update(changes)
    return data


class Tables(unittest.TestCase):
    # SPEC-0202, criterion 9.
    def test_the_committed_table_is_what_the_rules_give(self):
        data = json.loads(gen.RULES.read_text(encoding="utf-8"))
        written = (gen.OUTPUT / "table.rs").read_text(encoding="utf-8")
        self.assertEqual(gen.render_table(data), written)

    def test_a_rule_that_names_an_unknown_acronym_is_refused(self):
        with self.assertRaisesRegex(gen.Bad, "NOPE"):
            gen.render_table(rules(features=[{"clause": "1", "drop": ["NOPE"]}]))

    def test_a_key_that_is_not_known_is_refused(self):
        with self.assertRaisesRegex(gen.Bad, "dorp"):
            gen.render_table(rules(features=[{"clause": "1", "dorp": []}]))


class Catalogue(unittest.TestCase):
    def faults(self, **changes):
        return gen.Catalogue(CATALOGUE).faults(rules(**changes))

    def test_rules_that_fit_have_no_faults(self):
        self.assertEqual(self.faults(), [])

    # SPEC-0202, criterion 9.
    def test_names_and_values_that_are_gone_are_each_reported(self):
        found = self.faults(
            classes=[[1, "BOY", "Barge"]],
            attributes=[[75, "COLOUR", "featureName.colour"]],
            values={"COLOUR": {"1": [["colour", "3"]]}},
        )
        self.assertEqual(
            found,
            [
                "no feature type Barge",
                "featureName.colour: featureName has no colour",
                "colour: no value 3",
            ],
        )

    # SPEC-0211, criteria 1 and 4.
    def test_what_phrases_and_zones_name_is_checked_too(self):
        phrases = {"INFORM": {"Wave farm": [["nothing", "1"]]}}
        found = self.faults(
            features=[{"clause": "1", "features": ["Buoy"], "phrases": phrases}],
            zones={"feature": "Barge", "codes": {}},
        )
        self.assertEqual(found, ["nothing: no attribute nothing", "no feature type Barge"])

    def test_the_values_a_type_permits_are_written_as_bits(self):
        text = gen.render_values(gen.Catalogue(CATALOGUE), "0")
        self.assertIn('("colour", 0x6),', text)
        self.assertIn('("colour", 0x4, &["Buoy"]),', text)


if __name__ == "__main__":
    unittest.main()
