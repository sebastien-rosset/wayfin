"""Tests for the protected-path rules in .claude/hooks/protected.sh and the hooks that use them.

The protected set is the charter, budgets and plugin contract; the hooks and their configuration;
and the files that gate merging. Everything else, including the other workflows and the agents and
skills, is an ordinary file. Run: python3 -m unittest discover -s tools/tests
"""

import json
import pathlib
import shutil
import subprocess
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
HOOKS = ROOT / ".claude" / "hooks"

PROTECTED = [
    "CHARTER.md",
    "goals/budgets.toml",
    "wit/plugin.wit",
    ".claude/settings.json",
    ".claude/hooks/protected.sh",
    ".claude/hooks/a-new-hook.sh",
    ".github/CODEOWNERS",
    ".github/workflows/ci.yml",
    ".github/workflows/pr-rules.yml",
]
ORDINARY = [
    ".github/workflows/fuzz.yml",
    ".github/workflows/nightly.yml",
    ".github/workflows/mise-lock.yml",
    ".github/workflows/third-party-data.yml",
    ".github/dependabot.yml",
    ".github/pull_request_template.md",
    ".claude/agents/reviewer.md",
    ".claude/skills/feature-from-spec/SKILL.md",
    ".claude/test-paths.txt",
    "crates/ingest/src/nmea0183.rs",
    "mise.toml",
]


def reason(path: str) -> str:
    out = subprocess.run(
        ["bash", "-c", f'. "{HOOKS}/protected.sh"; protected_reason "{ROOT}" "{path}"'],
        capture_output=True, text=True, check=True,
    )
    return out.stdout.strip()


def bash_hook(command: str) -> int:
    payload = json.dumps({"tool_input": {"command": command}})
    return subprocess.run(
        ["bash", str(HOOKS / "protect-paths-bash.sh")],
        input=payload, capture_output=True, text=True,
        env={"PATH": "/usr/bin:/bin:/usr/local/bin", "CLAUDE_PROJECT_DIR": str(ROOT)},
    ).returncode


class ProtectedReasonTests(unittest.TestCase):
    def test_gates_and_hooks_are_protected(self):
        for path in PROTECTED:
            self.assertNotEqual(reason(path), "", path)

    def test_everything_else_is_ordinary(self):
        for path in ORDINARY:
            self.assertEqual(reason(path), "", path)

    def test_every_existing_hook_file_is_protected(self):
        for hook in HOOKS.iterdir():
            self.assertNotEqual(reason(f".claude/hooks/{hook.name}"), "", hook.name)


@unittest.skipUnless(shutil.which("jq"), "the hooks need jq")
class BashHookTests(unittest.TestCase):
    def test_blocks_writes_to_protected_paths(self):
        for command in (
            "sed -i s/a/b/ .github/workflows/ci.yml",
            "echo x > .github/CODEOWNERS",
            "rm .claude/hooks/protect-paths.sh",
            "cp /tmp/x .claude/settings.json",
        ):
            self.assertEqual(bash_hook(command), 2, command)

    def test_allows_writes_to_ordinary_workflow_and_agent_files(self):
        for command in (
            "sed -i s/a/b/ .github/workflows/fuzz.yml",
            "echo x > .github/dependabot.yml",
            "cp /tmp/x .claude/agents/reviewer.md",
        ):
            self.assertEqual(bash_hook(command), 0, command)


if __name__ == "__main__":
    unittest.main()
