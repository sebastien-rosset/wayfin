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
        for path in (".github/workflows/fuzz.yml", "tools/fuzz-targets.py", "mise.toml"):
            self.assertIsNone(fuzz_targets.crates_to_fuzz([path, "crates/ingest/src/lib.rs"]), path)

    def test_the_real_repository_has_the_geodesy_package(self):
        self.assertIn(("geodesy", ["geodesy"]), fuzz_targets.packages())


if __name__ == "__main__":
    unittest.main()
