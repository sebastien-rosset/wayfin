"""Tests for tools/coverage-report.py (ADR-0025): report first, fail only below a floor."""

import importlib.util
import json
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("coverage_report", HERE.parent / "coverage-report.py")
coverage_report = importlib.util.module_from_spec(SPEC)
sys.modules["coverage_report"] = coverage_report
SPEC.loader.exec_module(coverage_report)


def export(*files: tuple[str, int, int]) -> dict:
    return {
        "data": [
            {"files": [{"filename": name, "summary": {"lines": {"count": c, "covered": v}}} for name, c, v in files]}
        ]
    }


class PerCrateTests(unittest.TestCase):
    def test_files_of_one_crate_are_added_up(self):
        data = export(
            ("/work/crates/ingest/src/lib.rs", 10, 9),
            ("/work/crates/ingest/src/nmea0183/parse.rs", 90, 81),
            ("/work/crates/route/src/lib.rs", 4, 1),
        )
        self.assertEqual(
            coverage_report.per_crate(data),
            {"ingest": {"count": 100, "covered": 90}, "route": {"count": 4, "covered": 1}},
        )

    def test_files_outside_crate_sources_are_ignored(self):
        data = export(
            ("/home/.cargo/registry/src/x/lib.rs", 50, 50),
            ("/work/crates/ingest/tests/it.rs", 5, 5),
            ("/work/crates/ingest/fuzz/fuzz_targets/a.rs", 5, 0),
        )
        self.assertEqual(coverage_report.per_crate(data), {})


class ReportTests(unittest.TestCase):
    CRATES = {"ingest": {"count": 100, "covered": 90}, "route": {"count": 4, "covered": 1}}

    def test_without_floors_nothing_fails(self):
        text, ok = coverage_report.report(self.CRATES, {})
        self.assertTrue(ok)
        self.assertIn("| ingest | 100 | 90 | 90.0% | 90% | none | reported |", text)

    def test_a_crate_below_the_goal_is_marked_but_passes(self):
        text, ok = coverage_report.report(self.CRATES, {})
        self.assertTrue(ok)
        self.assertIn("25.0% (below goal)", text)

    def test_a_crate_below_its_floor_fails(self):
        budgets = {"testing": {"line_coverage_min": {"ingest": 0.91}}}
        text, ok = coverage_report.report(self.CRATES, budgets)
        self.assertFalse(ok)
        self.assertIn("| FAIL |", text)

    def test_a_crate_at_its_floor_passes(self):
        budgets = {"testing": {"line_coverage_min": {"ingest": 0.90}}}
        text, ok = coverage_report.report(self.CRATES, budgets)
        self.assertTrue(ok)
        self.assertIn("| pass |", text)

    def test_a_floor_for_a_crate_with_no_code_fails(self):
        budgets = {"testing": {"line_coverage_min": {"navcore": 0.5}}}
        _, ok = coverage_report.report({"navcore": {"count": 0, "covered": 0}}, budgets)
        self.assertFalse(ok)

    def test_the_goal_can_be_set_in_the_budgets(self):
        text, _ = coverage_report.report(self.CRATES, {"testing": {"line_coverage_goal_core": 0.8}})
        self.assertIn("| 80% |", text)
        self.assertNotIn("90.0% (below goal)", text)


class MainTests(unittest.TestCase):
    def test_missing_input_is_an_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(coverage_report.main(["x", str(pathlib.Path(tmp, "none.json"))]), 1)

    def test_reads_the_json_export(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp, "coverage.json")
            path.write_text(json.dumps(export(("/w/crates/ingest/src/lib.rs", 10, 10))))
            self.assertEqual(coverage_report.main(["x", str(path)]), 0)


if __name__ == "__main__":
    unittest.main()
