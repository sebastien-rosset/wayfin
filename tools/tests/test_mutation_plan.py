"""Tests for tools/mutation-plan.py (ADR-0025): how a pull request's mutation run is split."""

import importlib.util
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("mutation_plan", ROOT / "tools" / "mutation-plan.py")
PLAN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PLAN)


def mutants(count: int, package: str = "engine") -> list[dict]:
    return [{"package": package}] * count


class PlanTests(unittest.TestCase):
    def test_no_mutant_takes_no_shard(self):
        planned = PLAN.plan([])
        self.assertEqual((planned["any"], planned["total"], planned["shards"]), ("false", "0", "[]"))

    def test_the_shards_follow_the_number_of_mutants(self):
        for count, shards in [(1, 1), (15, 1), (16, 2), (200, 14)]:
            planned = PLAN.plan(mutants(count))
            self.assertEqual(planned["total"], str(shards), count)
            self.assertEqual(json.loads(planned["shards"]), list(range(shards)))

    def test_the_shards_are_capped(self):
        self.assertEqual(PLAN.plan(mutants(5000))["total"], str(PLAN.MOST_SHARDS))

    def test_each_mutated_package_is_named_once(self):
        planned = PLAN.plan(mutants(2, "mail") + mutants(3, "engine"))
        self.assertEqual(planned["packages"], "--package engine --package mail")

    def test_an_empty_list_file_is_no_mutant(self):
        with tempfile.TemporaryDirectory() as folder:
            listed = Path(folder) / "mutants.json"
            listed.write_text("", encoding="utf-8")
            out = StringIO()
            with redirect_stdout(out):
                self.assertEqual(PLAN.main(["mutation-plan.py", str(listed)]), 0)
        self.assertIn("any=false\n", out.getvalue())


class WorkflowTests(unittest.TestCase):
    def test_a_change_without_rust_files_is_not_judged(self):
        """`plan` is skipped then, so the job's `any` must come from the step before it."""
        workflow = (ROOT / ".github" / "workflows" / "mutants-pr.yml").read_text(encoding="utf-8")
        self.assertIn("any: ${{ steps.plan.outputs.any || steps.changed.outputs.any }}", workflow)


if __name__ == "__main__":
    unittest.main()
