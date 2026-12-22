"""Tests for tools/mutation-score.py (ADR-0025): the gate reads the score, not cargo-mutants' exit code."""

import importlib.util
import json
import pathlib
import sys
import tempfile
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("mutation_score", HERE.parent / "mutation-score.py")
mutation_score = importlib.util.module_from_spec(SPEC)
sys.modules["mutation_score"] = mutation_score
SPEC.loader.exec_module(mutation_score)

BUDGETS = {"testing": {"mutation_score_min": {"default": 0.70, "ingest": 0.85}}}


def outcome(package: str, summary: str, name: str = "m") -> dict:
    return {"scenario": {"Mutant": {"package": package, "name": f"{package}:{name}"}}, "summary": summary}


def outcomes(package: str, caught: int, missed: int = 0, unviable: int = 0, timeout: int = 0) -> dict:
    rows = [{"scenario": "Baseline", "summary": "Success"}]
    rows += [outcome(package, "CaughtMutant", f"c{i}") for i in range(caught)]
    rows += [outcome(package, "MissedMutant", f"s{i}") for i in range(missed)]
    rows += [outcome(package, "Unviable", f"u{i}") for i in range(unviable)]
    rows += [outcome(package, "Timeout", f"t{i}") for i in range(timeout)]
    return {"outcomes": rows}


class ScoreTests(unittest.TestCase):
    def test_score_is_caught_over_caught_plus_missed_and_ignores_unviable(self):
        packages = mutation_score.tally(outcomes("ingest", caught=164, missed=6, unviable=12))
        self.assertAlmostEqual(mutation_score.score(packages["ingest"]), 164 / 170)

    def test_a_timeout_counts_as_missed(self):
        packages = mutation_score.tally(outcomes("route", caught=7, timeout=3))
        self.assertAlmostEqual(mutation_score.score(packages["route"]), 0.7)

    def test_the_baseline_run_is_not_a_mutant(self):
        self.assertEqual(mutation_score.tally(outcomes("ingest", caught=1)).keys(), {"ingest"})

    def test_nothing_tested_has_no_score(self):
        packages = mutation_score.tally(outcomes("ingest", caught=0, unviable=4))
        self.assertIsNone(mutation_score.score(packages["ingest"]))


class ThresholdTests(unittest.TestCase):
    def test_a_package_entry_wins_over_the_core_default(self):
        self.assertEqual(mutation_score.threshold(BUDGETS, "ingest"), 0.85)
        self.assertEqual(mutation_score.threshold(BUDGETS, "route"), 0.70)

    def test_the_default_alone_is_enough(self):
        budgets = {"testing": {"mutation_score_min": {"default": 0.7}}}
        self.assertEqual(mutation_score.threshold(budgets, "ingest"), 0.7)

    def test_a_package_added_later_gets_the_default(self):
        self.assertEqual(mutation_score.threshold(BUDGETS, "a-crate-that-does-not-exist-yet"), 0.70)

    def test_no_default_is_an_error_even_for_a_package_with_an_entry_missing(self):
        for budgets in ({}, {"testing": {}}, {"testing": {"mutation_score_min": {"ingest": 0.85}}}):
            with self.assertRaises(ValueError):
                mutation_score.threshold(budgets, "route")

    def test_a_package_entry_does_not_need_a_default(self):
        budgets = {"testing": {"mutation_score_min": {"ingest": 0.85}}}
        self.assertEqual(mutation_score.threshold(budgets, "ingest"), 0.85)

    def test_the_real_budgets_file_has_a_default_and_it_is_a_fraction(self):
        budgets = tomllib.loads(mutation_score.BUDGETS.read_text(encoding="utf-8"))
        default = budgets["testing"]["mutation_score_min"]["default"]
        self.assertTrue(0 < default <= 1)
        self.assertEqual(mutation_score.threshold(budgets, "any-crate"), default)

    def test_every_entry_in_the_real_budgets_file_is_a_fraction(self):
        budgets = tomllib.loads(mutation_score.BUDGETS.read_text(encoding="utf-8"))
        for package, value in budgets["testing"]["mutation_score_min"].items():
            self.assertTrue(0 < value <= 1, package)


class ReportTests(unittest.TestCase):
    def report(self, data, budgets=BUDGETS):
        return mutation_score.report(mutation_score.tally(data), budgets)

    def test_survivors_alone_do_not_fail_when_the_score_holds(self):
        text, ok = self.report(outcomes("ingest", caught=164, missed=6))
        self.assertTrue(ok)
        self.assertIn("| ingest | 164 | 6 | 0 | 0.965 | 0.85 | pass |", text)
        self.assertIn("ingest:s0", text)  # survivors are listed for review

    def test_a_score_below_the_package_minimum_fails(self):
        _, ok = self.report(outcomes("ingest", caught=80, missed=20))  # 0.80 < 0.85
        self.assertFalse(ok)

    def test_the_same_score_passes_a_package_with_the_lower_minimum(self):
        _, ok = self.report(outcomes("route", caught=80, missed=20))
        self.assertTrue(ok)

    def test_one_failing_package_fails_the_run(self):
        data = outcomes("route", caught=10)
        data["outcomes"] += outcomes("ingest", caught=1, missed=9)["outcomes"]
        _, ok = self.report(data)
        self.assertFalse(ok)

    def test_a_score_exactly_at_the_minimum_passes(self):
        _, ok = self.report(outcomes("route", caught=7, missed=3))
        self.assertTrue(ok)

    def test_no_mutants_at_all_fails(self):
        text, ok = self.report({"outcomes": [{"scenario": "Baseline", "summary": "Success"}]})
        self.assertFalse(ok)
        self.assertIn("no mutants were tested", text)

    def test_a_package_with_nothing_viable_fails(self):
        text, ok = self.report(outcomes("ingest", caught=0, unviable=3))
        self.assertFalse(ok)
        self.assertIn("none tested", text)


class PullRequestRunTests(unittest.TestCase):
    """The run on changed lines: few mutants, and sometimes none."""

    def report(self, data, **options):
        return mutation_score.report(mutation_score.tally(data), BUDGETS, **options)

    def test_too_few_mutants_are_reported_and_not_failed(self):
        text, ok = self.report(outcomes("ingest", caught=1, missed=2), min_tested=10)
        self.assertTrue(ok)
        self.assertIn("reported (under 10 tested)", text)

    def test_enough_mutants_are_judged(self):
        _, ok = self.report(outcomes("ingest", caught=10, missed=3), min_tested=10)  # 0.77 < 0.85
        self.assertFalse(ok)

    def test_exactly_the_minimum_tested_is_judged(self):
        _, ok = self.report(outcomes("route", caught=6, missed=4), min_tested=10)  # 0.60 < 0.70
        self.assertFalse(ok)

    def test_nothing_to_test_passes_when_allowed(self):
        text, ok = self.report({"outcomes": [{"scenario": "Baseline", "summary": "Success"}]}, allow_empty=True)
        self.assertTrue(ok)
        self.assertIn("nothing to test", text)

    def test_only_unviable_mutants_pass_when_allowed(self):
        _, ok = self.report(outcomes("ingest", caught=0, unviable=3), allow_empty=True)
        self.assertTrue(ok)

    def test_a_missing_output_folder_passes_when_allowed(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(mutation_score.main(["x", tmp, "--allow-empty"]), 0)

    def test_the_options_can_come_in_any_order(self):
        with tempfile.TemporaryDirectory() as tmp:
            pathlib.Path(tmp, "outcomes.json").write_text(json.dumps(outcomes("route", caught=1, missed=2)))
            self.assertEqual(mutation_score.main(["x", "--min-tested", "10", tmp, "--allow-empty"]), 0)
            self.assertEqual(mutation_score.main(["x", tmp]), 1)

    def test_a_bad_min_tested_is_a_usage_error(self):
        self.assertEqual(mutation_score.main(["x", "--min-tested", "many"]), 2)


class MainTests(unittest.TestCase):
    def test_missing_output_is_an_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(mutation_score.main(["x", tmp]), 1)

    def test_reads_outcomes_json_from_the_folder(self):
        with tempfile.TemporaryDirectory() as tmp:
            pathlib.Path(tmp, "outcomes.json").write_text(json.dumps(outcomes("route", caught=9, missed=1)))
            self.assertEqual(mutation_score.main(["x", tmp]), 0)


class ShardedRunTests(unittest.TestCase):
    """A pull request run split over shards: every shard writes its own folder, one gate judges all."""

    def folder(self, tmp: str, name: str, data: dict | None) -> str:
        path = pathlib.Path(tmp, name)
        path.mkdir()
        if data is not None:
            (path / "outcomes.json").write_text(json.dumps(data))
        return str(path)

    def test_merge_puts_the_outcomes_of_every_shard_together(self):
        merged = mutation_score.merge([outcomes("ingest", caught=2), outcomes("ingest", caught=3, missed=1)])
        packages = mutation_score.tally(merged)
        self.assertEqual((packages["ingest"]["caught"], packages["ingest"]["missed"]), (5, 1))

    def test_merge_of_nothing_is_empty(self):
        self.assertEqual(mutation_score.tally(mutation_score.merge([])), {})

    def test_the_minimum_tested_counts_all_shards_not_each(self):
        # Each shard alone has 8 tested (reported, not judged); together 16 are tested at 0.75 < 0.85.
        with tempfile.TemporaryDirectory() as tmp:
            a = self.folder(tmp, "a", outcomes("ingest", caught=6, missed=2))
            b = self.folder(tmp, "b", outcomes("ingest", caught=6, missed=2))
            self.assertEqual(mutation_score.main(["x", a, "--min-tested", "10"]), 0)
            self.assertEqual(mutation_score.main(["x", a, b, "--min-tested", "10"]), 1)

    def test_shards_that_pass_together_pass(self):
        with tempfile.TemporaryDirectory() as tmp:
            a = self.folder(tmp, "a", outcomes("ingest", caught=9, missed=1))
            b = self.folder(tmp, "b", outcomes("ingest", caught=10))
            self.assertEqual(mutation_score.main(["x", a, b, "--min-tested", "10"]), 0)

    def test_a_shard_with_no_mutants_is_skipped_when_allowed(self):
        with tempfile.TemporaryDirectory() as tmp:
            a = self.folder(tmp, "a", outcomes("ingest", caught=10))
            b = self.folder(tmp, "b", None)
            self.assertEqual(mutation_score.main(["x", a, b, "--allow-empty"]), 0)
            self.assertEqual(mutation_score.main(["x", b, a, "--allow-empty"]), 0)

    def test_a_shard_with_no_output_is_an_error_when_not_allowed(self):
        with tempfile.TemporaryDirectory() as tmp:
            a = self.folder(tmp, "a", outcomes("ingest", caught=10))
            b = self.folder(tmp, "b", None)
            self.assertEqual(mutation_score.main(["x", a, b]), 1)

    def test_all_shards_empty_passes_when_allowed(self):
        with tempfile.TemporaryDirectory() as tmp:
            a = self.folder(tmp, "a", None)
            b = self.folder(tmp, "b", None)
            self.assertEqual(mutation_score.main(["x", a, b, "--allow-empty"]), 0)

    def test_a_package_in_only_one_shard_is_judged_on_its_own(self):
        with tempfile.TemporaryDirectory() as tmp:
            a = self.folder(tmp, "a", outcomes("ingest", caught=10))
            b = self.folder(tmp, "b", outcomes("route", caught=5, missed=5))
            self.assertEqual(mutation_score.main(["x", a, b, "--min-tested", "10"]), 1)  # route 0.5 < 0.7


if __name__ == "__main__":
    unittest.main()
