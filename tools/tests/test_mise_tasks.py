"""The task names that other files and the aggregate tasks rely on (mise.toml, ADR-0024)."""

import re
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TASKS = tomllib.loads((ROOT / "mise.toml").read_text(encoding="utf-8"))["tasks"]


def called(task: str) -> list[str]:
    return [step["task"] for step in TASKS[task]["run"]]


class MiseTaskTests(unittest.TestCase):
    def test_lint_runs_every_lint_task(self):
        parts = {name for name in TASKS if name.startswith("lint:")}
        self.assertEqual(parts - set(called("lint")), set())

    def test_check_code_runs_lint_and_every_test_task(self):
        parts = {name for name in TASKS if name.startswith("test:")}
        self.assertEqual({"lint", *parts} - set(called("check:code")), set())

    def test_every_task_a_task_calls_exists(self):
        for name, task in TASKS.items():
            steps = task["run"] if isinstance(task["run"], list) else []
            for step in steps:
                if isinstance(step, dict) and "*" not in step["task"]:
                    self.assertIn(step["task"], TASKS, f"{name} calls it")

    def test_every_task_a_workflow_runs_exists(self):
        for workflow in (ROOT / ".github" / "workflows").glob("*.yml"):
            text = workflow.read_text(encoding="utf-8")
            for task in re.findall(r"mise run (?:-q )?([a-z0-9][a-z0-9:-]*)", text):
                self.assertIn(task, TASKS, f"{workflow.name} runs it")


if __name__ == "__main__":
    unittest.main()
