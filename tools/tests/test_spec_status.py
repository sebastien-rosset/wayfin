"""The report of which acceptance criteria of the specs have tests."""

import importlib.util
import pathlib
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
spec = importlib.util.spec_from_file_location("spec_status", ROOT / "tools" / "spec-status.py")
status = importlib.util.module_from_spec(spec)
spec.loader.exec_module(status)


def criteria(*numbers, extra=""):
    lines = "".join(f"{n}. **Given** a thing, **then** result {n}.\n" for n in numbers)
    return f"# SPEC\n\n## Acceptance criteria\n\n{lines}\n## Out of scope\n\n{extra}\n"


class Repo(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = pathlib.Path(directory.name)

    def write(self, path, text):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")

    def states(self, number="0001"):
        report = status.report(self.root)
        return {c: entry.state for c, entry in report.specs[number].items()}


class TagTests(Repo):
    def test_a_comment_in_a_test_covers_the_criteria_it_names(self):
        self.write("specs/0001-a.md", criteria(1, 2, 3, 4, 5, 6, 7))
        self.write("crates/a/tests/t.rs", "// SPEC-0001, criteria 1, 3 to 5 and\n// 7.\n")
        self.assertEqual(
            self.states(),
            {"1": "tested", "2": "untracked", "3": "tested", "4": "tested", "5": "tested",
             "6": "untracked", "7": "tested"},
        )

    def test_a_bare_criterion_belongs_to_the_spec_in_the_file_header(self):
        self.write("specs/0001-a.md", criteria(1, 2))
        self.write("specs/0002-b.md", criteria(1, 2))
        self.write(
            "crates/a/src/x/tests.rs",
            "//! SPEC-0001.\n\n// Criterion 2: a thing (see SPEC-0002).\n",
        )
        self.assertEqual(self.states("0001"), {"1": "untracked", "2": "tested"})
        self.assertEqual(self.states("0002"), {"1": "untracked", "2": "untracked"})

    def test_a_bare_criterion_in_a_file_of_two_specs_covers_nothing(self):
        self.write("specs/0001-a.md", criteria(1))
        self.write("specs/0002-b.md", criteria(1))
        self.write("crates/a/tests/t.rs", "//! SPEC-0001 and SPEC-0002.\n\n// Criterion 1.\n")
        self.assertEqual(self.states("0001"), {"1": "untracked"})

    def test_code_that_is_not_a_test_covers_nothing(self):
        self.write("specs/0001-a.md", criteria(1, 2))
        self.write(
            "crates/a/src/lib.rs",
            "// SPEC-0001, criterion 1.\n#[cfg(test)]\nmod tests {\n// SPEC-0001, criterion 2.\n}\n",
        )
        self.assertEqual(self.states(), {"1": "untracked", "2": "tested"})

    def test_fuzz_targets_and_tool_tests_are_tests(self):
        self.write("specs/0001-a.md", criteria(1, 2))
        self.write("crates/a/fuzz/fuzz_targets/f.rs", "//! SPEC-0001, criterion 1.\n")
        self.write("tools/tests/test_x.py", "# SPEC-0001, criterion 2.\n")
        self.assertEqual(self.states(), {"1": "tested", "2": "tested"})


class TableTests(Repo):
    def table(self, *rows):
        text = "## Tests\n\n| Criterion | Test | Kind |\n| --- | --- | --- |\n"
        return text + "".join(f"| {c} | {t} | unit |\n" for c, t in rows)

    def test_a_row_covers_when_every_test_it_names_exists(self):
        rows = self.table(
            ("1", "`a::x::tests::works`"),
            ("2", "`works`, `gone`"),
            ("3", "`crates/a/tests/t.rs`"),
            ("4", "`crates/a/tests/t.rs::works`"),
            ("5", "`crates/a/tests/t.rs::helper`"),
            ("6", "`never_panics_*`"),
            ("7", "by hand"),
        )
        self.write("specs/0001-a.md", criteria(1, 2, 3, 4, 5, 6, 7) + rows)
        self.write(
            "crates/a/tests/t.rs",
            "#[test]\nfn works() {}\nfn helper() {}\n#[test]\nfn never_panics_on_x() {}\n",
        )
        self.assertEqual(
            self.states(),
            {"1": "tested", "2": "untracked", "3": "tested", "4": "tested", "5": "untracked",
             "6": "tested", "7": "untracked"},
        )

    def test_modules_benches_and_fuzz_targets_can_be_named(self):
        rows = self.table(
            ("1", "`a::x::tests`"),
            ("2", "`crates/a/fuzz` (`gpx`)"),
            ("3", "`crates/a/benches/b.rs`"),
            ("4", "`a::y::tests`"),
        )
        self.write("specs/0001-a.md", criteria(1, 2, 3, 4) + rows)
        self.write("crates/a/src/x/tests.rs", "#[test]\nfn works() {}\n")
        self.write("crates/a/fuzz/fuzz_targets/gpx.rs", "")
        self.write("crates/a/benches/b.rs", "")
        self.assertEqual(self.states(), {"1": "tested", "2": "tested", "3": "tested", "4": "untracked"})


class DeferredTests(Repo):
    def test_a_line_defers_criteria_or_the_whole_spec_to_an_issue(self):
        self.write("specs/0001-a.md", criteria(1, 2, 3, extra="Not implemented: #12, criteria 2 to 3."))
        self.write("specs/0002-b.md", criteria(1, extra="- Not implemented: #13"))
        self.write("crates/a/tests/t.rs", "// SPEC-0001, criteria 1 and 2.\n")
        self.assertEqual(self.states("0001"), {"1": "tested", "2": "deferred", "3": "deferred"})
        self.assertEqual(self.states("0002"), {"1": "deferred"})
        self.assertEqual(status.report(self.root).specs["0001"]["3"].issue, "12")
        self.assertEqual(status.report(self.root).errors, [])

    def test_a_line_that_names_no_such_criterion_is_an_error(self):
        self.write("specs/0001-a.md", criteria(1, extra="Not implemented: #12, criterion 9."))
        self.assertIn("0001", status.report(self.root).errors[0])

    def test_a_line_without_an_issue_is_an_error(self):
        self.write("specs/0001-a.md", criteria(1, extra="Not implemented: later."))
        self.assertIn("0001", status.report(self.root).errors[0])

    def test_a_spec_without_numbered_criteria_is_an_error(self):
        self.write("specs/0001-a.md", "# SPEC\n\n## Acceptance criteria\n\n- a thing\n")
        self.assertIn("0001", status.report(self.root).errors[0])


class CheckTests(Repo):
    def test_only_criteria_outside_the_baseline_fail(self):
        self.write("specs/0001-a.md", criteria(1, 2))
        self.write("tools/spec-status-baseline.txt", "# comment\n0001 1\n")
        self.assertEqual(status.check(self.root), ["SPEC-0001 criterion 2"])
        self.assertEqual(status.main(["--check"], self.root), 1)
        self.write("crates/a/tests/t.rs", "// SPEC-0001, criterion 2.\n")
        self.assertEqual(status.main(["--check"], self.root), 0)

    def test_update_only_takes_entries_out_of_the_baseline(self):
        self.write("specs/0001-a.md", criteria(1, 2, 3))
        self.write("tools/spec-status-baseline.txt", "# comment\n0001 1 2\n")
        self.write("crates/a/tests/t.rs", "// SPEC-0001, criterion 1.\n")
        status.main(["--update"], self.root)
        text = (self.root / "tools/spec-status-baseline.txt").read_text(encoding="utf-8")
        self.assertEqual(text, "# comment\n0001 2\n")


class RepositoryTests(unittest.TestCase):
    def test_every_criterion_is_tested_deferred_or_in_the_baseline(self):
        self.assertEqual(status.check(ROOT), [])
        self.assertEqual(status.report(ROOT).errors, [])


if __name__ == "__main__":
    unittest.main()
