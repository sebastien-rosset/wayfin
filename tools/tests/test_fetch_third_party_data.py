"""Tests for tools/fetch_third_party_data.py, using a throwaway local git repository as the source.

Run: python3 -m unittest discover -s tools/tests
"""

import functools
import hashlib
import http.server
import importlib.util
import io
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest
import zipfile
from unittest import mock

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

    def test_a_local_entry_is_checked_only_once_fetched_and_fetched_only_when_named(self):
        entry = {**self.entry, "local": True, "dest": "target/demo", "tree_sha256": "0" * 64}
        self.assertIsNone(tpd.check_entry(entry, root=self.root))
        (self.root / "target" / "demo").mkdir(parents=True)
        self.assertIn("does not match", tpd.check_entry(entry, root=self.root))
        self.assertEqual(tpd.selected([entry], [], tpd.is_fetched_unasked), [])
        self.assertEqual(tpd.selected([entry], ["demo"], lambda e: True), [entry])

    def test_only_a_local_folder_left_behind_is_stale(self):
        entry = {**self.entry, "local": True, "dest": "target/demo", "tree_sha256": "0" * 64}
        self.assertFalse(tpd.is_stale_download(entry, root=self.root))
        dest = self.root / "target" / "demo"
        dest.mkdir(parents=True)
        self.assertTrue(tpd.is_stale_download(entry, root=self.root))
        self.assertFalse(tpd.is_stale_download({**entry, "tree_sha256": tpd.tree_hash(dest)},
                                               root=self.root))
        # A committed folder that does not match is a fault, never something to redo.
        self.assertFalse(tpd.is_stale_download({**entry, "local": False}, root=self.root))

    def test_an_http_file_may_be_in_a_folder_and_a_wrong_checksum_leaves_nothing(self):
        # SPEC-0321, criterion 5.
        source = self.tmp / "served.bin"
        source.write_bytes(b"cell")
        spec = {"url": source.as_uri(), "filename": "set/ROOT/cell.000",
                "sha256": hashlib.sha256(b"cell").hexdigest()}
        entry = {"id": "files", "dest": "target/files", "kind": "http", "local": True, "files": [spec]}
        tpd.fetch_entry(entry, root=self.root)
        dest = self.root / "target" / "files"
        self.assertEqual((dest / "set" / "ROOT" / "cell.000").read_bytes(), b"cell")
        shutil.rmtree(dest)
        spec["sha256"] = "0" * 64
        with self.assertRaises(SystemExit):
            tpd.fetch_entry(entry, root=self.root)
        self.assertFalse(dest.exists())

    def test_a_local_folder_that_matches_is_not_fetched_again(self):
        # SPEC-0321, criterion 5.
        dest = self.root / "target" / "files"
        dest.mkdir(parents=True)
        (dest / "cell").write_bytes(b"cell")
        # A source that is not there: fetching it would fail.
        spec = {"url": (self.tmp / "gone").as_uri(), "filename": "cell", "sha256": "0" * 64}
        entry = {"id": "files", "dest": "target/files", "kind": "http", "local": True,
                 "files": [spec], "tree_sha256": tpd.tree_hash(dest)}
        manifest = self.tmp / "sources.json"
        tpd.save_manifest([entry], manifest)
        with mock.patch.object(tpd, "ROOT", self.root), mock.patch.object(tpd, "MANIFEST", manifest):
            self.assertEqual(tpd.main(["fetch", "files"]), 0)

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

    def test_include_keeps_only_the_matching_files_at_their_paths(self):
        del self.entry["subdir"]
        self.entry["include"] = ["data/*.txt"]
        tpd.fetch_entry(self.entry, root=self.root)
        dest = self.root / self.entry["dest"]
        self.assertEqual((dest / "data" / "a.txt").read_text(), "one\n")
        self.assertFalse((dest / "other.txt").exists())

    def test_an_include_pattern_that_matches_nothing_is_an_error(self):
        self.entry["include"] = ["*.log"]
        with self.assertRaises(SystemExit):
            tpd.fetch_entry(self.entry, root=self.root)

    def test_exclude_leaves_a_matching_file_out(self):
        del self.entry["subdir"]
        self.entry["include"] = ["data/*.txt", "other.txt"]
        self.entry["exclude"] = ["other.txt"]
        tpd.fetch_entry(self.entry, root=self.root)
        dest = self.root / self.entry["dest"]
        self.assertTrue((dest / "data" / "a.txt").exists())
        self.assertFalse((dest / "other.txt").exists())

    def test_excluding_a_file_that_does_not_exist_is_an_error(self):
        self.entry["include"] = ["a.txt"]
        self.entry["exclude"] = ["gone.txt"]
        with self.assertRaises(SystemExit):
            tpd.fetch_entry(self.entry, root=self.root)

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

    def commit(self, path: str, text: str) -> str:
        (self.upstream / path).write_text(text)
        git(self.upstream, "add", "-A")
        git(self.upstream, "commit", "-q", "-m", path)
        return git(self.upstream, "rev-parse", "HEAD")

    def test_refresh_moves_a_branch_source_only_when_a_kept_file_changes(self):
        self.entry["ref"] = "main"
        tpd.fetch_entry(self.entry, root=self.root)
        self.commit("other.txt", "outside the subdir\n")
        self.assertFalse(tpd.refresh_entry(self.entry, self.root))
        self.assertEqual(self.entry["commit"], self.v1)
        head = self.commit("data/a.txt", "two\n")
        self.assertTrue(tpd.refresh_entry(self.entry, self.root))
        self.assertEqual(self.entry["commit"], head)
        self.assertIsNone(tpd.check_entry(self.entry, root=self.root))

    def test_refresh_leaves_a_release_where_it_is_and_reports_a_newer_one(self):
        tpd.fetch_entry(self.entry, root=self.root)
        self.entry["ref"] = "v1"
        self.commit("data/a.txt", "two\n")
        git(self.upstream, "tag", "v2")
        git(self.upstream, "tag", "v3rc1")
        self.assertFalse(tpd.refresh_entry(self.entry, self.root))
        self.assertEqual(self.entry["commit"], self.v1)
        self.assertEqual(tpd.newer_release(*tpd.pinned_release(self.entry)), "v2")
        self.assertIsNone(tpd.newer_release(self.entry["url"], "v2"))

    def test_a_moved_source_is_described_by_its_commits_and_files(self):
        self.entry["ref"] = "main"
        tpd.fetch_entry(self.entry, root=self.root)
        (self.upstream / "data" / "b.txt").write_text("new\n")
        head = self.commit("data/a.txt", "two\n")
        lines = "\n".join(tpd.refresh_entry(self.entry, self.root))
        self.assertIn(f"`{self.v1[:7]}` to `{head[:7]}`", lines)
        self.assertIn("1 file added: `b.txt`.", lines)
        self.assertIn("1 file changed: `a.txt`.", lines)

    def test_a_new_chart_edition_is_described(self):
        for folder, edition in (("old", "1.4"), ("new", "1.5")):
            (self.tmp / folder).mkdir()
            cell = {"name": "US1X", "edition": edition, "issued": "2026-12-22"}
            (self.tmp / folder / "FETCHED.json").write_text(json.dumps({"cells": [cell]}))
        self.assertEqual(tpd.describe({}, self.tmp / "old", self.tmp / "new", None),
                         ["- Chart `US1X`: edition 1.4 to 1.5, issued 2026-12-22."])

    def test_the_title_names_what_is_updated(self):
        self.assertEqual(tpd.pull_request_title(["A"]), "Update A")
        self.assertEqual(tpd.pull_request_title(["A", "B"]), "Update A and B")
        self.assertEqual(tpd.pull_request_title(["A", "B", "C"]), "Update A, B and 1 other source")

    def test_the_description_passes_the_pull_request_rules(self):
        body = tpd.pull_request_body([("A", ["- x"])], ["B: v2 is out, v1 is held"])
        for line in ("Charter job: None", "Spec: none, third-party data", "Issues: none", "### A",
                     "- B: v2 is out, v1 is held"):
            self.assertIn(line, body.splitlines())

    def test_manifest_round_trips(self):
        path = self.tmp / "sources.json"
        tpd.save_manifest([self.entry], path)
        self.assertEqual(tpd.load_manifest(path), [self.entry])

    def test_committed_manifest_matches_the_committed_folders(self):
        # Offline check of the real data: the same thing CI can run.
        for entry in tpd.load_manifest():
            self.assertIsNone(tpd.check_entry(entry), entry["id"])


CATALOGUE = """<?xml version="1.0" encoding="UTF-8"?>
<DS_Series xmlns="http://www.isotc211.org/2005/gmd" xmlns:gco="http://www.isotc211.org/2005/gco"
           xmlns:gml="http://www.opengis.net/gml/3.2">
{cells}
</DS_Series>
"""

CELL = """<composedOf><DS_DataSet><has><MD_Metadata>
  <identificationInfo><MD_DataIdentification>
    <citation><CI_Citation>
      <title><gco:CharacterString>{name}</gco:CharacterString></title>
      <date><CI_Date><date><gco:Date>2026-12-01</gco:Date></date>
        <dateType><CI_DateTypeCode codeListValue="publication">publication</CI_DateTypeCode></dateType></CI_Date></date>
      <edition><gco:CharacterString>{edition}</gco:CharacterString></edition>
    </CI_Citation></citation>
    <extent><EX_Extent><geographicElement><EX_BoundingPolygon><polygon><gml:Polygon><gml:exterior><gml:LinearRing>
      <gml:pos>{s} {w}</gml:pos><gml:pos>{s} {e}</gml:pos><gml:pos>{n} {e}</gml:pos><gml:pos>{n} {w}</gml:pos><gml:pos>{s} {w}</gml:pos>
    </gml:LinearRing></gml:exterior></gml:Polygon></polygon></EX_BoundingPolygon></geographicElement></EX_Extent></extent>
  </MD_DataIdentification></identificationInfo>
  <distributionInfo><MD_Distribution><transferOptions><MD_DigitalTransferOptions><onLine><CI_OnlineResource>
    <linkage><URL>{base}/{name}.zip</URL></linkage>
  </CI_OnlineResource></onLine></MD_DigitalTransferOptions></transferOptions></MD_Distribution></distributionInfo>
</MD_Metadata></has></DS_DataSet></composedOf>"""

# name, west, south, east, north
CELLS = [("US5IN01M", -122.7, 48.3, -122.5, 48.5),   # inside the box
         ("US2WIDE1", -130.0, 40.0, -120.0, 50.0),   # overview cell that covers the box
         ("US5OUT01", -120.0, 35.0, -119.0, 36.0)]   # far away


class SnapshotTests(unittest.TestCase):
    """http sources and snapshots, against a throwaway local server."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp = pathlib.Path(self._tmp.name)
        self.site = self.tmp / "site"
        self.site.mkdir()
        for name, *_ in CELLS:
            buffer = io.BytesIO()
            with zipfile.ZipFile(buffer, "w") as z:
                z.writestr(f"ENC_ROOT/{name}/{name}.000", name)
            (self.site / f"{name}.zip").write_bytes(buffer.getvalue())
        (self.site / "tides.json").write_text(json.dumps({"predictions": [1, 2]}))

        class Quiet(http.server.SimpleHTTPRequestHandler):
            def log_message(self, *args):
                pass

        self.server = http.server.ThreadingHTTPServer(
            ("127.0.0.1", 0), functools.partial(Quiet, directory=str(self.site)))
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.base = f"http://127.0.0.1:{self.server.server_port}"
        cells = "\n".join(CELL.format(name=n, edition="3", w=w, s=s, e=e, n=nn, base=self.base)
                          for n, w, s, e, nn in CELLS)
        (self.site / "cat.xml").write_text(CATALOGUE.format(cells=cells))
        self.root = self.tmp / "repo"
        self.root.mkdir()

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        self._tmp.cleanup()

    def enc_entry(self, **select):
        return {"id": "enc", "dest": "third-party-data/noaa/enc", "kind": "http", "mode": "snapshot",
                "select": {"catalogue": f"{self.base}/cat.xml",
                           "bboxes": {"area": [-122.8, 48.2, -122.4, 48.6]}, **select}}

    def test_catalogue_is_parsed_with_name_box_edition_date_and_url(self):
        cells = {c["name"]: c for c in tpd.parse_catalogue((self.site / "cat.xml").read_bytes())}
        self.assertEqual(set(cells), {n for n, *_ in CELLS})
        cell = cells["US5IN01M"]
        self.assertEqual(cell["bbox"], [-122.7, 48.3, -122.5, 48.5])
        self.assertEqual((cell["edition"], cell["issued"]), ("3", "2026-12-01"))
        self.assertEqual(cell["url"], f"{self.base}/US5IN01M.zip")

    def test_selection_keeps_cells_that_touch_a_box_and_drops_the_rest(self):
        entry = self.enc_entry()
        tpd.fetch_entry(entry, root=self.root)
        dest = self.root / entry["dest"]
        self.assertTrue((dest / "US5IN01M/ENC_ROOT/US5IN01M/US5IN01M.000").is_file())
        self.assertTrue((dest / "US2WIDE1").is_dir())
        self.assertFalse((dest / "US5OUT01").exists())
        record = json.loads((dest / "FETCHED.json").read_text())
        self.assertEqual([c["name"] for c in record["cells"]], ["US2WIDE1", "US5IN01M"])
        self.assertEqual(len(record["cells"][0]["sha256"]), 64)
        self.assertRegex(record["fetched_utc"], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")

    def test_a_cell_that_another_folder_holds_is_not_taken_again(self):
        held = self.root / "third-party-data/noaa/held/US2WIDE1"
        held.mkdir(parents=True)
        entry = self.enc_entry(without_cells_of="third-party-data/noaa/held")
        tpd.fetch_entry(entry, root=self.root)
        dest = self.root / entry["dest"]
        self.assertFalse((dest / "US2WIDE1").exists())
        record = json.loads((dest / "FETCHED.json").read_text())
        self.assertEqual([c["name"] for c in record["cells"]], ["US5IN01M"])

    def test_a_folder_that_is_not_there_to_leave_out_is_an_error(self):
        with self.assertRaises(SystemExit):
            tpd.fetch_entry(self.enc_entry(without_cells_of="third-party-data/noaa/gone"), root=self.root)

    def test_selection_over_the_size_limit_is_refused(self):
        with self.assertRaises(SystemExit):
            tpd.fetch_entry(self.enc_entry(max_bytes=10), root=self.root)

    def test_an_empty_selection_is_an_error(self):
        entry = self.enc_entry(bboxes={"nowhere": [10, 10, 11, 11]})
        with self.assertRaises(SystemExit):
            tpd.fetch_entry(entry, root=self.root)

    def test_files_are_saved_and_a_wrong_pinned_hash_is_refused(self):
        entry = {"id": "t", "dest": "third-party-data/noaa/t", "kind": "http", "mode": "snapshot",
                 "files": [{"url": f"{self.base}/tides.json", "filename": "tides.json"}]}
        tpd.fetch_entry(entry, root=self.root)
        self.assertEqual(json.loads((self.root / entry["dest"] / "tides.json").read_text())["predictions"], [1, 2])
        entry["files"][0]["sha256"] = "0" * 64
        with self.assertRaises(SystemExit):
            tpd.fetch_entry(entry, root=self.root)

    def test_snapshot_command_records_the_hash_and_verify_then_passes(self):
        manifest = self.tmp / "sources.json"
        entry = self.enc_entry()
        tpd.save_manifest([entry], manifest)
        tpd.ROOT, saved = self.root, tpd.ROOT
        tpd.MANIFEST, saved_manifest = manifest, tpd.MANIFEST
        try:
            self.assertEqual(tpd.main(["snapshot"]), 0)
            [updated] = tpd.load_manifest(manifest)
            self.assertEqual(len(updated["tree_sha256"]), 64)
            self.assertIn("snapshot_utc", updated)
            self.assertIsNone(tpd.check_entry(updated, root=self.root))
            (self.root / updated["dest"] / "US2WIDE1" / "extra").write_text("x")
            self.assertIn("does not match", tpd.check_entry(updated, root=self.root))
        finally:
            tpd.ROOT, tpd.MANIFEST = saved, saved_manifest

    def test_dry_run_changes_nothing(self):
        manifest = self.tmp / "sources.json"
        tpd.save_manifest([self.enc_entry()], manifest)
        tpd.ROOT, saved = self.root, tpd.ROOT
        tpd.MANIFEST, saved_manifest = manifest, tpd.MANIFEST
        try:
            self.assertEqual(tpd.main(["snapshot", "--dry-run"]), 0)
            self.assertFalse((self.root / "third-party-data").exists())
            self.assertNotIn("tree_sha256", tpd.load_manifest(manifest)[0])
        finally:
            tpd.ROOT, tpd.MANIFEST = saved, saved_manifest

    def test_refresh_rewrites_a_snapshot_only_when_its_files_change(self):
        (self.site / "v.json").write_text('{"v": 1}')
        entry = {"id": "t", "dest": "third-party-data/noaa/t", "kind": "http", "mode": "snapshot",
                 "files": [{"url": f"{self.base}/v.json", "filename": "v.json"}]}
        self.assertTrue(tpd.refresh_entry(entry, self.root))
        record = self.root / entry["dest"] / "FETCHED.json"
        record.write_text("as committed")
        self.assertFalse(tpd.refresh_entry(entry, self.root))
        self.assertEqual(record.read_text(), "as committed")
        (self.site / "v.json").write_text('{"v": 2}')
        self.assertTrue(tpd.refresh_entry(entry, self.root))
        self.assertIsNone(tpd.check_entry(entry, root=self.root))

    def test_fetch_leaves_snapshot_entries_alone(self):
        manifest = self.tmp / "sources.json"
        tpd.save_manifest([self.enc_entry()], manifest)
        tpd.ROOT, saved = self.root, tpd.ROOT
        tpd.MANIFEST, saved_manifest = manifest, tpd.MANIFEST
        try:
            self.assertEqual(tpd.main(["fetch"]), 0)
            self.assertFalse((self.root / "third-party-data").exists())
        finally:
            tpd.ROOT, tpd.MANIFEST = saved, saved_manifest

    def test_an_error_object_in_a_json_answer_is_refused(self):
        (self.site / "bad.json").write_text(json.dumps({"error": {"message": "no data for this station"}}))
        entry = {"id": "t", "dest": "third-party-data/noaa/t", "kind": "http", "mode": "snapshot",
                 "files": [{"url": f"{self.base}/bad.json", "filename": "bad.json"}]}
        with self.assertRaises(SystemExit):
            tpd.fetch_entry(entry, root=self.root)
        self.assertFalse((self.root / entry["dest"]).exists())

    def test_a_missing_url_is_an_error_not_a_traceback(self):
        with self.assertRaises(SystemExit):
            tpd.download(f"{self.base}/nope.zip", tries=1)


if __name__ == "__main__":
    unittest.main()
