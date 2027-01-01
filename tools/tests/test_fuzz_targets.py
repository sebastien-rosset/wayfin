"""Tests for tools/fuzz-targets.py (ADR-0023): fuzz packages are found, not listed by hand."""

import importlib.util
import pathlib
import sys
import tempfile
import textwrap
import unittest

HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("fuzz_targets", HERE.parent / "fuzz-targets.py")
fuzz_targets = importlib.util.module_from_spec(SPEC)
sys.modules["fuzz_targets"] = fuzz_targets
SPEC.loader.exec_module(fuzz_targets)


def make_package(root: pathlib.Path, crate: str, targets: list[str]) -> None:
    folder = root / "crates" / crate / "fuzz"
    folder.mkdir(parents=True)
    bins = "".join(f'[[bin]]\nname = "{t}"\npath = "fuzz_targets/{t}.rs"\n\n' for t in targets)
    (folder / "Cargo.toml").write_text(
        textwrap.dedent(f'[package]\nname = "{crate}-fuzz"\nversion = "0.0.0"\n\n') + bins + "[workspace]\n"
    )


class FindPackagesTests(unittest.TestCase):
    def test_a_new_package_is_found_with_all_its_targets(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            make_package(root, "geodesy", ["geodesy"])
            make_package(root, "ingest", ["nmea0183_parse", "signalk_parse"])
            self.assertEqual(
                fuzz_targets.packages(root),
                [("geodesy", ["geodesy"]), ("ingest", ["nmea0183_parse", "signalk_parse"])],
            )

    def test_crates_without_a_fuzz_package_are_ignored(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "crates" / "navcore").mkdir(parents=True)
            self.assertEqual(fuzz_targets.packages(root), [])

    def test_matrix_has_one_entry_per_target(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            make_package(root, "ingest", ["a", "b"])
            self.assertEqual(
                fuzz_targets.matrix(root),
                {"include": [{"crate": "ingest", "target": "a"}, {"crate": "ingest", "target": "b"}]},
            )


class PerCrateTests(unittest.TestCase):
    def test_grouped_matrix_has_one_entry_per_crate_with_time_for_each_target(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            make_package(root, "geodesy", ["geodesy"])
            make_package(root, "ingest", ["a", "b", "c"])
            self.assertEqual(
                fuzz_targets.matrix(root, by_crate=True),
                {"include": [{"crate": "geodesy", "timeout": 22}, {"crate": "ingest", "timeout": 26}]},
            )

    def test_every_target_of_the_crate_runs_even_after_one_fails(self):
        ran = []

        def fuzz(crate, target, seconds):
            ran.append((crate, target, seconds))
            return 1 if target == "a" else 0

        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            make_package(root, "ingest", ["a", "b"])
            self.assertEqual(fuzz_targets.run_crate("ingest", 60, root, fuzz), 1)
        self.assertEqual(ran, [("ingest", "a", 60), ("ingest", "b", 60)])

    def test_a_crate_whose_targets_all_pass_succeeds_and_an_unknown_crate_does_not(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            make_package(root, "ingest", ["a"])
            self.assertEqual(fuzz_targets.run_crate("ingest", 60, root, lambda *_: 0), 0)
            self.assertEqual(fuzz_targets.run_crate("navcore", 60, root, lambda *_: 0), 2)


class ChangedCratesTests(unittest.TestCase):
    def test_only_the_changed_crate_is_fuzzed(self):
        self.assertEqual(
            fuzz_targets.crates_to_fuzz(["crates/ingest/src/lib.rs", "docs/plan.md"]), {"ingest"}
        )

    def test_a_change_to_the_fuzz_package_itself_counts(self):
        self.assertEqual(
            fuzz_targets.crates_to_fuzz(["crates/ingest/fuzz/fuzz_targets/x.rs"]), {"ingest"}
        )

    def test_unrelated_changes_fuzz_nothing(self):
        self.assertEqual(fuzz_targets.crates_to_fuzz(["README.md", "specs/0005.md"]), set())

    def test_changing_the_fuzz_workflow_or_script_fuzzes_everything(self):
        for path in (".github/workflows/fuzz.yml", "tools/fuzz-targets.py", "mise.fuzz.toml"):
            self.assertIsNone(fuzz_targets.crates_to_fuzz([path, "crates/ingest/src/lib.rs"]), path)

    def test_a_change_to_the_shared_tool_file_fuzzes_nothing_by_itself(self):
        self.assertEqual(fuzz_targets.crates_to_fuzz(["mise.toml", "mise.lock"]), set())

    def test_the_real_repository_has_the_geodesy_package(self):
        self.assertIn(("geodesy", ["geodesy", "magnetic_model"]), fuzz_targets.packages())


if __name__ == "__main__":
    unittest.main()
