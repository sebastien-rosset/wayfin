"""Tests for the sign-off (DCO) check in tools/check-pr.py, on a throwaway git repository.

Run: python3 -m unittest discover -s tools/tests
"""

import importlib.util
import pathlib
import subprocess
import sys
import tempfile
import unittest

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


if __name__ == "__main__":
    unittest.main()
