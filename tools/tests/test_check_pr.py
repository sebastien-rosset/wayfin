"""Tests for tools/check-pr.py: sign-off (DCO) and changed tests on a throwaway git repository, and the
lines the description needs.

Run: python3 -m unittest discover -s tools/tests
"""

import importlib.util
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("check_pr", HERE.parent / "check-pr.py")
check_pr = importlib.util.module_from_spec(SPEC)
sys.modules["check_pr"] = check_pr
SPEC.loader.exec_module(check_pr)


class Repo:
    def __init__(self, path):
        self.path = path
        self.git("init", "-q", "-b", "main")
        self.git("commit", "-q", "--allow-empty", "-m", "base", author=("Base", "base@example.com"))
        self.base = self.git("rev-parse", "HEAD").strip()

    def git(self, *args, author=None, committer=None):
        env = {"PATH": "/usr/bin:/bin:/usr/local/bin", "HOME": str(self.path)}
        name, email = author or ("A", "a@example.com")
        cname, cemail = committer or (name, email)
        env.update(GIT_AUTHOR_NAME=name, GIT_AUTHOR_EMAIL=email, GIT_COMMITTER_NAME=cname, GIT_COMMITTER_EMAIL=cemail)
        return subprocess.run(["git", *args], cwd=self.path, env=env, check=True, capture_output=True, text=True).stdout

    def commit(self, message, **kw):
        self.git("commit", "-q", "--allow-empty", "-m", message, **kw)

    def bad(self):
        return check_pr.unsigned_commits(self.base, "HEAD", cwd=self.path)


class SignoffTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.repo = Repo(pathlib.Path(self._tmp.name))

    def test_signed_commit_passes(self):
        self.repo.commit("Fix it\n\nSigned-off-by: A <a@example.com>")
        self.assertEqual(self.repo.bad(), [])

    def test_unsigned_commit_is_reported_with_its_subject(self):
        self.repo.commit("Fix it")
        (bad,) = self.repo.bad()
        self.assertTrue(bad.endswith(" Fix it"), bad)

    def test_sign_off_by_someone_else_is_reported(self):
        self.repo.commit("Fix it\n\nSigned-off-by: B <b@example.com>")
        self.assertEqual(len(self.repo.bad()), 1)

    def test_committer_may_sign_for_an_author_who_did_not(self):
        self.repo.commit("Fix it\n\nSigned-off-by: C <c@example.com>", author=("A", "a@example.com"), committer=("C", "c@example.com"))
        self.assertEqual(self.repo.bad(), [])

    def test_email_case_does_not_matter(self):
        self.repo.commit("Fix it\n\nSigned-off-by: A <A@Example.com>")
        self.assertEqual(self.repo.bad(), [])

    def test_a_sign_off_line_anywhere_in_the_message_counts(self):
        self.repo.commit("Fix it\n\nSome text\nSigned-off-by: A <a@example.com>\nMore text")
        self.assertEqual(self.repo.bad(), [])

    def test_dependabot_commit_is_exempt(self):
        self.repo.commit("Bump x", author=("dependabot[bot]", "49699333+dependabot[bot]@users.noreply.github.com"))
        self.assertEqual(self.repo.bad(), [])

    def test_a_person_whose_name_looks_like_a_bot_is_not_exempt(self):
        self.repo.commit("Bump x", author=("dependabot[bot]", "someone@example.com"))
        self.assertEqual(len(self.repo.bad()), 1)

    def test_merge_commit_is_exempt_but_its_parents_are_checked(self):
        self.repo.git("checkout", "-q", "-b", "side")
        self.repo.commit("Side work\n\nSigned-off-by: A <a@example.com>")
        self.repo.git("checkout", "-q", "main")
        self.repo.commit("Main work\n\nSigned-off-by: A <a@example.com>")
        self.repo.base = self.repo.git("rev-parse", "HEAD~1").strip()
        self.repo.git("merge", "-q", "--no-ff", "-m", "Merge side", "side")
        self.assertEqual(self.repo.bad(), [])


class ExistingTestsTests(unittest.TestCase):
    """Test files that already existed and were changed are reported; new test files are not."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.path = pathlib.Path(self.tmp.name)
        (self.path / ".claude").mkdir()
        (self.path / ".claude" / "test-paths.txt").write_text(
            "# comment\n\n*/tests.rs\ncrates/*/tests/*\n"
        )
        self.repo = Repo(self.path)
        self.write("crates/a/src/lib.rs", "pub fn f() {}\n")
        self.write("crates/a/src/m/tests.rs", "// existing unit tests\n")
        self.write("crates/a/tests/it.rs", "// existing integration test\n")
        self.write("crates/a/tests/data/x.json", "{}\n")
        self.commit("tests on main")
        self.base = self.repo.git("rev-parse", "HEAD").strip()

    def write(self, rel, text):
        p = self.path / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)

    def commit(self, message):
        self.repo.git("add", "-A")
        self.repo.commit(message)

    def changed(self):
        return sorted(check_pr.changed_existing_tests(self.base, "HEAD", cwd=self.path))

    def test_adding_tests_is_not_reported(self):
        self.write("crates/a/src/n/tests.rs", "// new\n")
        self.write("crates/a/tests/new.rs", "// new\n")
        self.write("crates/a/tests/data/y.json", "{}\n")
        self.commit("add tests")
        self.assertEqual(self.changed(), [])

    def test_modifying_an_existing_test_is_reported(self):
        self.write("crates/a/src/m/tests.rs", "// refactored\n")
        self.write("crates/a/tests/data/x.json", "[]\n")
        self.commit("edit tests")
        self.assertEqual(self.changed(), ["crates/a/src/m/tests.rs", "crates/a/tests/data/x.json"])

    def test_deleting_an_existing_test_is_reported(self):
        (self.path / "crates/a/tests/it.rs").unlink()
        self.commit("delete test")
        self.assertEqual(self.changed(), ["crates/a/tests/it.rs"])

    def test_renaming_an_existing_test_is_reported(self):
        self.repo.git("mv", "crates/a/tests/it.rs", "crates/a/tests/renamed.rs")
        self.commit("rename test")
        self.assertEqual(self.changed(), ["crates/a/tests/it.rs"])

    def test_non_test_files_are_not_reported(self):
        self.write("crates/a/src/lib.rs", "pub fn f() { /* changed */ }\n")
        self.commit("edit code")
        self.assertEqual(self.changed(), [])

    def test_a_test_added_and_then_revised_in_the_same_pull_request_is_not_reported(self):
        self.write("crates/a/tests/new.rs", "// v1\n")
        self.commit("add")
        self.write("crates/a/tests/new.rs", "// v2 after review\n")
        self.commit("revise")
        self.assertEqual(self.changed(), [])

    def test_changed_tests_never_fail_the_check(self):
        env = {
            "PR_BODY": "Charter job: None\nSpec: none, test\nIssues: none",
            "BASE_SHA": "a" * 40,
            "HEAD_SHA": "b" * 40,
        }
        with (
            mock.patch.dict(os.environ, env),
            mock.patch.object(check_pr, "changed_existing_tests", return_value=["crates/a/tests/it.rs"]),
            mock.patch.object(check_pr, "unsigned_commits", return_value=[]),
            mock.patch("builtins.print") as printed,
        ):
            self.assertEqual(check_pr.main(), 0)
        output = " ".join(str(c.args[0]) for c in printed.call_args_list)
        self.assertIn("crates/a/tests/it.rs", output)


class DescriptionTests(unittest.TestCase):
    """The description names the issues it finishes or advances, or says there are none (#165)."""

    HEAD = "Charter job: None\nSpec: none, test\n"

    def run_main(self, body):
        with (
            mock.patch.dict(os.environ, {"PR_BODY": body}, clear=True),
            mock.patch("builtins.print") as printed,
        ):
            code = check_pr.main()
        return code, "\n".join(str(c.args[0]) for c in printed.call_args_list)

    def assert_passes(self, lines):
        code, output = self.run_main(self.HEAD + lines)
        self.assertEqual(code, 0, f"{lines!r}: {output}")

    def assert_needs_issues(self, lines):
        code, output = self.run_main(self.HEAD + lines)
        self.assertEqual(code, 1, repr(lines))
        self.assertIn("Issues:", output, repr(lines))

    def test_issues_none_passes(self):
        self.assert_passes("Issues: none")
        self.assert_passes("issues: None.\r\n\r\n## What and why")
        self.assert_passes("Issues: none, a typo fix")

    def test_closes_and_part_of_lines_pass_with_or_without_the_heading(self):
        self.assert_passes("Closes #12")
        self.assert_passes("Part of #7")
        self.assert_passes("Issues:\r\nCloses #12\r\nPart of #7")
        self.assert_passes("Issues: Closes #12")
        self.assert_passes("- Closes #12")

    def test_no_issues_line_fails(self):
        self.assert_needs_issues("## What and why\n\nIt fixes the thing.")

    def test_an_empty_issues_line_fails(self):
        self.assert_needs_issues("Issues:")
        self.assert_needs_issues("Issues:\n\n## What and why")
        self.assert_needs_issues("Issues: TBD")
        self.assert_needs_issues("Issues: nonetheless")

    def test_the_untouched_template_fails(self):
        template = (HERE.parent.parent / ".github" / "pull_request_template.md").read_text()
        code, output = self.run_main(template)
        self.assertEqual(code, 1)
        for line in ("Charter job:", "Spec:", "Issues:"):
            self.assertIn(line, output)

    def test_an_issue_mentioned_in_prose_or_in_a_comment_does_not_count(self):
        self.assert_needs_issues("This is like the case that Closes #12 handled.")
        self.assert_needs_issues("<!-- Closes #12 -->")
        self.assert_needs_issues("<!--\nIssues: none\n-->")


if __name__ == "__main__":
    unittest.main()
