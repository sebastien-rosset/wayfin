"""The task names that other files and the aggregate tasks rely on (mise.toml, ADR-0024)."""

import re
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
def tasks_of(name: str) -> dict:
    return tomllib.loads((ROOT / name).read_text(encoding="utf-8")).get("tasks", {})


TASKS = tasks_of("mise.toml")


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

    def test_build_and_test_match_some_task(self):
        for name in ("build", "test"):
            self.assertEqual(called(name), [f"{name}:*"])
            self.assertTrue(any(task.startswith(f"{name}:") for task in TASKS), name)

    def test_every_task_a_run_command_names_exists(self):
        for name, task in TASKS.items():
            runs = task["run"] if isinstance(task["run"], list) else [task["run"]]
            for command in (run for run in runs if isinstance(run, str)):
                for other in re.findall(r"mise run (?:-q )?([a-z0-9][a-z0-9:-]*)", command):
                    self.assertIn(other, TASKS, f"{name} runs it")

    def test_every_task_a_workflow_runs_exists(self):
        for workflow in (ROOT / ".github" / "workflows").glob("*.yml"):
            text = workflow.read_text(encoding="utf-8")
            # A workflow that sets MISE_ENV also has that environment's tasks.
            known = dict(TASKS)
            for env in re.findall(r"MISE_ENV(?:: *|=)([a-z0-9]+)", text):
                if (ROOT / f"mise.{env}.toml").is_file():
                    known |= tasks_of(f"mise.{env}.toml")
            for task in re.findall(r"mise run (?:-q )?([a-z0-9][a-z0-9:-]*)", text):
                self.assertIn(task, known, f"{workflow.name} runs it")


if __name__ == "__main__":
    unittest.main()
