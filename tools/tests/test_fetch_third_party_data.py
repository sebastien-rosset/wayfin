"""Tests for tools/fetch_third_party_data.py, using a throwaway local git repository as the source.

Run: python3 -m unittest discover -s tools/tests
"""

import functools
import http.server
import importlib.util
import io
import json
import pathlib
import subprocess
import sys
import tempfile
import threading
import unittest
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("fetch_tpd", HERE.parent / "fetch_third_party_data.py")
tpd = importlib.util.module_from_spec(SPEC)
sys.modules["fetch_tpd"] = tpd
SPEC.loader.exec_module(tpd)


def git(cwd, *args):
    return subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args],
        cwd=cwd, check=True, capture_output=True, text=True,
    ).stdout.strip()


class FetchTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = pathlib.Path(self._tmp.name)
        self.upstream = self.tmp / "upstream"
        (self.upstream / "data").mkdir(parents=True)
        (self.upstream / "data" / "a.txt").write_text("one\n")
        (self.upstream / "other.txt").write_text("not wanted\n")
        git(self.upstream, "init", "-q", "-b", "main")
        git(self.upstream, "add", "-A")
        git(self.upstream, "commit", "-q", "-m", "v1")
        git(self.upstream, "tag", "v1")
        self.v1 = git(self.upstream, "rev-parse", "HEAD")
        self.root = self.tmp / "repo"
        self.root.mkdir()
        self.entry = {
            "id": "demo", "dest": "third-party-data/demo", "kind": "git",
            "url": self.upstream.as_uri(), "ref": "v1", "commit": self.v1, "subdir": "data",
        }

    def tearDown(self):
        self._tmp.cleanup()

    def test_tree_hash_depends_on_names_and_bytes(self):
        a = self.tmp / "a"; a.mkdir(); (a / "f").write_text("x")
        b = self.tmp / "b"; b.mkdir(); (b / "g").write_text("x")
        c = self.tmp / "c"; c.mkdir(); (c / "f").write_text("y")
        self.assertEqual(tpd.tree_hash(a), tpd.tree_hash(a))
        self.assertNotEqual(tpd.tree_hash(a), tpd.tree_hash(b))
        self.assertNotEqual(tpd.tree_hash(a), tpd.tree_hash(c))

    def test_fetch_copies_only_the_subdir_and_no_git_metadata(self):
        tpd.fetch_entry(self.entry, root=self.root)
        dest = self.root / self.entry["dest"]
        self.assertEqual((dest / "a.txt").read_text(), "one\n")
        self.assertFalse((dest / "other.txt").exists())
        self.assertFalse((dest / ".git").exists())

    def test_check_passes_after_fetch_and_fails_after_a_change(self):
        tpd.fetch_entry(self.entry, root=self.root)
        self.entry["tree_sha256"] = tpd.tree_hash(self.root / self.entry["dest"])
        self.assertIsNone(tpd.check_entry(self.entry, root=self.root))
        (self.root / self.entry["dest"] / "a.txt").write_text("edited\n")
        self.assertIn("does not match", tpd.check_entry(self.entry, root=self.root))

    def test_check_reports_a_missing_folder(self):
        self.entry["tree_sha256"] = "0" * 64
        self.assertIn("is missing", tpd.check_entry(self.entry, root=self.root))

    def test_fetch_is_pinned_to_the_commit_even_if_upstream_moves(self):
        (self.upstream / "data" / "a.txt").write_text("two\n")
        git(self.upstream, "commit", "-q", "-am", "v2")
        tpd.fetch_entry(self.entry, root=self.root)
        self.assertEqual((self.root / self.entry["dest"] / "a.txt").read_text(), "one\n")

    def test_resolve_ref_reads_tags_and_branches(self):
        self.assertEqual(tpd.resolve_ref(self.upstream.as_uri(), "v1"), self.v1)
        self.assertEqual(tpd.resolve_ref(self.upstream.as_uri(), "main"), self.v1)
        with self.assertRaises(SystemExit):
            tpd.resolve_ref(self.upstream.as_uri(), "nope")

    def test_manifest_round_trips(self):
        path = self.tmp / "sources.json"
        tpd.save_manifest([self.entry], path)
        self.assertEqual(tpd.load_manifest(path), [self.entry])

    def test_committed_manifest_matches_the_committed_folders(self):
        # Offline check of the real data: the same thing CI can run.
        for entry in tpd.load_manifest():
            self.assertIsNone(tpd.check_entry(entry), entry["id"])


class LiveHttpTests(unittest.TestCase):
    """http sources, against a throwaway local server."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = pathlib.Path(self._tmp.name)
        self.site = self.tmp / "site"
        self.site.mkdir()
        buffer = io.BytesIO()
        with zipfile.ZipFile(buffer, "w") as z:
            z.writestr("ENC_ROOT/US5XX01M/US5XX01M.000", "cell")
        (self.site / "cells.zip").write_bytes(buffer.getvalue())
        (self.site / "tides.json").write_text(json.dumps({"predictions": [1, 2]}))
        class Quiet(http.server.SimpleHTTPRequestHandler):
            def log_message(self, *args):
                pass

        handler = functools.partial(Quiet, directory=str(self.site))
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.base = f"http://127.0.0.1:{self.server.server_port}"
        self.root = self.tmp / "repo"
        self.root.mkdir()

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        self._tmp.cleanup()

    def entry(self, **extra):
        return {"id": "live", "dest": "third-party-data/.cache/live", "kind": "http", "files": [
            {"url": f"{self.base}/cells.zip", "unzip": True},
            {"url": f"{self.base}/tides.json", "filename": "tides.json"},
        ], **extra}

    def test_live_fetch_unzips_saves_and_records_what_was_fetched(self):
        tpd.fetch_entry(self.entry(), root=self.root)
        dest = self.root / "third-party-data/.cache/live"
        self.assertTrue((dest / "ENC_ROOT/US5XX01M/US5XX01M.000").is_file())
        self.assertEqual(json.loads((dest / "tides.json").read_text())["predictions"], [1, 2])
        record = json.loads((dest / "FETCHED.json").read_text())
        self.assertEqual(record["id"], "live")
        self.assertEqual(len(record["files"]), 2)
        self.assertEqual(len(record["files"][0]["sha256"]), 64)
        self.assertRegex(record["fetched_utc"], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")

    def test_live_entries_have_nothing_to_verify(self):
        self.assertIsNone(tpd.check_entry(self.entry(), root=self.root))

    def test_pinned_file_with_the_wrong_hash_is_refused(self):
        entry = self.entry()
        entry["files"][1]["sha256"] = "0" * 64
        with self.assertRaises(SystemExit):
            tpd.fetch_entry(entry, root=self.root)
        self.assertFalse((self.root / entry["dest"]).exists())

    def test_pinned_file_with_the_right_hash_is_accepted(self):
        import hashlib
        entry = self.entry()
        entry["files"][1]["sha256"] = hashlib.sha256((self.site / "tides.json").read_bytes()).hexdigest()
        tpd.fetch_entry(entry, root=self.root)
        self.assertTrue((self.root / entry["dest"] / "tides.json").is_file())

    def test_a_missing_url_is_an_error_not_a_traceback(self):
        entry = self.entry()
        entry["files"][0]["url"] = f"{self.base}/nope.zip"
        with self.assertRaises(SystemExit):
            tpd.download(entry["files"][0]["url"], tries=1)


if __name__ == "__main__":
    unittest.main()
