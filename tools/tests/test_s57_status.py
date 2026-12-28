"""The report of which S-57 object classes and attributes the engine supports."""

import contextlib
import importlib.util
import io
import pathlib
import re
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
spec = importlib.util.spec_from_file_location("s57_status", ROOT / "tools" / "s57-status.py")
status = importlib.util.module_from_spec(spec)
spec.loader.exec_module(status)


class SupportTests(unittest.TestCase):
    def support(self, text):
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "support.txt"
            path.write_text(text, encoding="utf-8")
            return status.read_support(path, {"DEPARE", "LIGHTS"})

    def test_a_line_gives_a_stage_to_the_classes_it_names(self):
        stages, errors = self.support("# comment\nread DEPARE LIGHTS\ndrawn DEPARE\n")
        self.assertEqual(stages, {"DEPARE": {"read", "drawn"}, "LIGHTS": {"read"}})
        self.assertEqual(errors, [])

    def test_an_unknown_stage_or_class_is_an_error(self):
        _, errors = self.support("painted DEPARE\nread ROCKS\n")
        self.assertEqual(len(errors), 2)


class RepositoryTests(unittest.TestCase):
    def test_the_catalogue_has_every_class_and_attribute_of_the_reference_charts(self):
        classes, attributes = status.catalogue(ROOT)
        used, used_attributes = status.chart_counts(ROOT)
        self.assertGreater(len(used), 100)
        self.assertEqual(set(used) - set(classes), set())
        self.assertLess(len(set(used_attributes) - set(attributes)), 4)

    def test_the_catalogue_has_all_of_edition_3_1(self):
        # IHO S-57 Appendix A, edition 3.1, names 181 object classes and 196 attributes with a code.
        classes, attributes = status.catalogue(ROOT)
        self.assertEqual(len(status.S57_CLASSES), 181)
        self.assertEqual(len(status.S57_ATTRIBUTES), 196)
        self.assertLessEqual(status.S57_CLASSES, set(classes))
        self.assertLessEqual(status.S57_ATTRIBUTES, set(attributes))

    def test_the_report_lists_every_class_of_the_catalogue(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(status.main([]), 0)
        classes, _ = status.catalogue(ROOT)
        listed = {line.split()[1] for line in out.getvalue().splitlines() if line[:5].strip().isdigit()}
        self.assertEqual(listed, {acronym for acronym, _ in classes.values()})

    def test_the_read_line_names_the_classes_the_reader_has_a_variant_for(self):
        source = (ROOT / "crates/chart-compiler/src/s57/codes.rs").read_text(encoding="utf-8")
        body = source[source.index("fn class("):source.index("_ => C::Other")]
        codes = {int(code) for code in re.findall(r"^\s*(\d+) => C::", body, re.MULTILINE)}
        classes, _ = status.catalogue(ROOT)
        acronyms = {acronym for acronym, _ in classes.values()}
        stages, _ = status.read_support(ROOT / status.SUPPORT, acronyms)
        self.assertEqual(
            {name for name, has in stages.items() if "read" in has},
            {classes[code][0] for code in codes},
        )

    def test_the_support_file_is_valid(self):
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(status.main(["--check"]), 0)


if __name__ == "__main__":
    unittest.main()
