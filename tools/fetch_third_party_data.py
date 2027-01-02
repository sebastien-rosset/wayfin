#!/usr/bin/env python3
"""Fetch, verify and update the third-party data in third-party-data/ (see its README).

The manifest `third-party-data/sources.json` describes every source. There are three kinds:

* git: a repository at an exact commit (`fetch` recreates it; `update` moves it to a newer tag).
  `subdir` keeps one folder of it; `include`, a list of glob patterns relative to that folder, keeps
  only the files that match, at the same relative paths, less those that `exclude` names.
* http with `sha256` on each file: a download pinned by hash (`fetch` recreates it).
  With `"local": true` it is not committed (its `dest` is under target/): `fetch ID` downloads it
  where a test needs it, unless the folder already matches, and `verify` checks it only when it is
  there.
* http `"mode": "snapshot"`: a source that changes under us (NOAA publishes weekly). `snapshot`
  downloads the current files, keeps what the entry selects and records the folder's hash. The
  folder is committed, so builds work offline; `fetch` does not touch it, and a refresh is an
  explicit `snapshot` followed by a reviewed commit. FETCHED.json in the folder records what was
  downloaded, when, and each file's edition, size and SHA-256.

    python3 tools/fetch_third_party_data.py verify               # offline: folders match the manifest
    python3 tools/fetch_third_party_data.py fetch [id ...]       # recreate pinned folders
    python3 tools/fetch_third_party_data.py fetch --stale        # redo local folders left behind
    python3 tools/fetch_third_party_data.py update ID --ref REF  # move a git source to REF
    python3 tools/fetch_third_party_data.py snapshot [id ...]    # refresh snapshot folders
    python3 tools/fetch_third_party_data.py snapshot --dry-run   # download to a temp dir, report only
    python3 tools/fetch_third_party_data.py refresh [id ...]     # take what upstream changed

`refresh` is what the scheduled workflow runs: it redoes snapshots and moves git sources that follow
a branch, and writes only where the kept files differ. A source pinned to a release is not moved,
because code names its folder; a newer release is reported as `newer release: ...`.

A snapshot entry may have `select`: {"catalogue": URL of an ISO 19115 ENC product catalogue,
"bboxes": {"name": [west, south, east, north]}, "max_bytes": N, "without_cells_of": folder}. Every cell whose bounding box
touches one of the boxes is downloaded into dest/<cell>/, except a cell that the folder
`without_cells_of` already holds. Only the Python standard library and
`git` are used.
"""

import argparse
import datetime
import hashlib
import io
import json
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import xml.etree.ElementTree as ET
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "third-party-data" / "sources.json"


def tree_hash(folder: pathlib.Path) -> str:
    """SHA-256 over the sorted relative paths and file hashes of a folder (names and bytes)."""
    outer = hashlib.sha256()
    for path in sorted(p for p in folder.rglob("*") if p.is_file()):
        inner = hashlib.sha256(path.read_bytes()).hexdigest()
        outer.update(f"{path.relative_to(folder).as_posix()}\0{inner}\n".encode())
    return outer.hexdigest()


def load_manifest(path: pathlib.Path | None = None) -> list:
    return json.loads((path or MANIFEST).read_text(encoding="utf-8"))["sources"]


def save_manifest(sources: list, path: pathlib.Path | None = None) -> None:
    (path or MANIFEST).write_text(json.dumps({"sources": sources}, indent=2) + "\n", encoding="utf-8")


def git(*args: str, cwd: pathlib.Path | None = None) -> str:
    done = subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True)
    return done.stdout.strip()


def resolve_ref(url: str, ref: str) -> str:
    """The commit a tag or branch points to (peeling annotated tags)."""
    out = git("ls-remote", url, ref, f"{ref}^{{}}")
    commits = {line.split("\t")[1]: line.split("\t")[0] for line in out.splitlines()}
    for name in (f"refs/tags/{ref}^{{}}", f"refs/tags/{ref}", f"refs/heads/{ref}"):
        if name in commits:
            return commits[name]
    raise SystemExit(f"{url}: no tag or branch called {ref}")


def checkout_git(url: str, commit: str, into: pathlib.Path) -> None:
    git("init", "-q", str(into))
    git("fetch", "-q", "--depth", "1", url, commit, cwd=into)
    git("checkout", "-q", "FETCH_HEAD", cwd=into)


def replace_folder(source: pathlib.Path, dest: pathlib.Path) -> None:
    if dest.exists():
        shutil.rmtree(dest)
    shutil.copytree(source, dest, ignore=shutil.ignore_patterns(".git"))


def keep_only(source: pathlib.Path, patterns: list, into: pathlib.Path, exclude: list | None = None) -> None:
    """Copy the files of `source` that match a pattern into `into`, at the same relative paths.
    A file named by `exclude` (a path relative to `source`) is left out."""
    left_out = {source / name for name in exclude or []}
    for path in sorted(left_out):
        if not path.is_file():
            raise SystemExit(f"excluded file {path.relative_to(source).as_posix()!r} does not exist")
    for pattern in patterns:
        matches = [p for p in source.glob(pattern) if p.is_file() and not p.is_symlink()]
        if not matches:
            raise SystemExit(f"include pattern {pattern!r} matches no file")
        for path in (p for p in matches if p not in left_out):
            target = into / path.relative_to(source)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)


def download(url: str, tries: int = 3) -> tuple:
    """The body and headers of a URL, with a few retries for network and server errors."""
    request = urllib.request.Request(url, headers={"User-Agent": "third-party-data-fetch"})
    for attempt in range(tries):
        try:
            with urllib.request.urlopen(request, timeout=120) as response:  # noqa: S310
                return response.read(), response.headers
        except (urllib.error.URLError, TimeoutError) as error:
            if attempt == tries - 1:
                raise SystemExit(f"{url}: {error}")
            time.sleep(2 ** attempt)
    raise SystemExit(f"{url}: no attempts made")


def is_snapshot(entry: dict) -> bool:
    return entry.get("mode") == "snapshot"


def is_fetched_unasked(entry: dict) -> bool:
    """Whether `fetch` with no id takes it: a pinned source that is committed."""
    return not is_snapshot(entry) and not entry.get("local")


def local(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def child(element, name: str):
    return next((c for c in element if local(c.tag) == name), None)


def chain(element, *names: str):
    for name in names:
        if element is None:
            return None
        element = child(element, name)
    return element


def text(element) -> str | None:
    return element.text.strip() if element is not None and element.text else None


def parse_catalogue(xml: bytes) -> list:
    """The cells of an ISO 19115 ENC product catalogue (NOAA's layout): name, bbox, edition,
    issue date and download URL. Matches on local element names, so namespace prefixes do not matter."""
    cells = []
    for meta in ET.fromstring(xml).iter():
        if local(meta.tag) != "MD_Metadata":
            continue
        ident = chain(meta, "identificationInfo", "MD_DataIdentification")
        citation = chain(ident, "citation", "CI_Citation")
        name = text(chain(citation, "title", "CharacterString"))
        lats, lons = [], []
        for node in ident.iter() if ident is not None else []:
            tag = local(node.tag)
            if tag in ("pos", "posList") and node.text:
                numbers = [float(x) for x in node.text.split()]
                lats += numbers[0::2]
                lons += numbers[1::2]
            elif tag == "westBoundLongitude":
                lons.append(float(text(chain(node, "Decimal"))))
            elif tag == "eastBoundLongitude":
                lons.append(float(text(chain(node, "Decimal"))))
            elif tag == "southBoundLatitude":
                lats.append(float(text(chain(node, "Decimal"))))
            elif tag == "northBoundLatitude":
                lats.append(float(text(chain(node, "Decimal"))))
        issued = None
        for date in citation.iter() if citation is not None else []:
            if local(date.tag) == "CI_Date":
                kind = chain(date, "dateType", "CI_DateTypeCode")
                if kind is not None and kind.get("codeListValue") == "publication":
                    issued = text(chain(date, "date", "Date"))
        url = None
        for node in meta.iter():
            if local(node.tag) == "URL" and node.text:
                url = node.text.strip()
                break
        if name and url and lats and lons:
            cells.append({
                "name": name, "url": url, "issued": issued,
                "edition": text(chain(citation, "edition", "CharacterString")),
                "bbox": [min(lons), min(lats), max(lons), max(lats)],
            })
    return cells


def touches(cell_bbox: list, box: list) -> bool:
    return not (cell_bbox[2] < box[0] or cell_bbox[0] > box[2] or cell_bbox[3] < box[1] or cell_bbox[1] > box[3])


def now_utc() -> str:
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def extract_zip(data: bytes, into: pathlib.Path) -> None:
    into.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        z.extractall(into)


def held_cells(entry: dict, root: pathlib.Path) -> set:
    """The names of the cells in the folder that `without_cells_of` names, which are not taken."""
    other = entry["select"].get("without_cells_of")
    if other is None:
        return set()
    if not (root / other).is_dir():
        raise SystemExit(f"{entry['id']}: without_cells_of: {other} is not a folder")
    return {p.name for p in (root / other).iterdir() if p.is_dir()}


def fetch_select(entry: dict, out: pathlib.Path, root: pathlib.Path) -> dict:
    """Download the cells that the entry selects into out/<cell>/. Returns the FETCHED.json body."""
    select = entry["select"]
    catalogue, _ = download(select["catalogue"])
    held = held_cells(entry, root)
    chosen = [c for c in parse_catalogue(catalogue)
              if c["name"] not in held and any(touches(c["bbox"], box) for box in select["bboxes"].values())]
    if not chosen:
        raise SystemExit(f"{entry['id']}: the catalogue has no cell inside the selected boxes")
    record, total = [], 0
    for cell in sorted(chosen, key=lambda c: c["name"]):
        data, headers = download(cell["url"])
        total += len(data)
        if total > select.get("max_bytes", 1 << 62):
            raise SystemExit(f"{entry['id']}: more than max_bytes ({select['max_bytes']}) selected; "
                             "narrow the boxes or raise the limit on purpose")
        extract_zip(data, out / cell["name"])
        record.append({**cell, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(),
                       "last_modified": headers.get("Last-Modified")})
    return {"catalogue": select["catalogue"], "cells": record}


def reject_error_body(entry_id: str, spec: dict, data: bytes) -> None:
    """APIs such as NOAA CO-OPS answer a bad request with HTTP 200 and an error object."""
    if not spec["filename"].endswith(".json"):
        return
    try:
        body = json.loads(data)
    except ValueError:
        raise SystemExit(f"{entry_id}: {spec['url']} did not return JSON")
    if isinstance(body, dict) and "error" in body:
        raise SystemExit(f"{entry_id}: {spec['url']} returned an error: {body['error']}")


def fetch_files(entry: dict, work: pathlib.Path, out: pathlib.Path) -> list:
    record = []
    for spec in entry["files"]:
        data, headers = download(spec["url"])
        digest = hashlib.sha256(data).hexdigest()
        if "sha256" in spec and digest != spec["sha256"]:
            raise SystemExit(f"{entry['id']}: {spec['url']} does not match its pinned SHA-256")
        if spec.get("unzip"):
            extract_zip(data, out)
        else:
            reject_error_body(entry["id"], spec, data)
            (out / spec["filename"]).parent.mkdir(parents=True, exist_ok=True)
            (out / spec["filename"]).write_bytes(data)
        record.append({"url": spec["url"], "sha256": digest, "bytes": len(data),
                       "last_modified": headers.get("Last-Modified")})
    return record


def fetch_entry(entry: dict, root: pathlib.Path | None = None, commit: str | None = None,
                dest: pathlib.Path | None = None) -> None:
    """Download an entry into its folder (or `dest`). Snapshot entries get a FETCHED.json."""
    dest = dest or (root or ROOT) / entry["dest"]
    with tempfile.TemporaryDirectory() as tmp:
        work = pathlib.Path(tmp)
        out = work / "out"
        out.mkdir()
        if entry["kind"] == "git":
            checkout_git(entry["url"], commit or entry["commit"], work / "src")
            out = work / "src" / entry.get("subdir", ".")
            if "include" in entry:
                keep_only(out, entry["include"], work / "kept", entry.get("exclude"))
                out = work / "kept"
        elif entry["kind"] == "http":
            body = fetch_select(entry, out, root or ROOT) if "select" in entry else {"files": fetch_files(entry, work, out)}
            if is_snapshot(entry):
                (out / "FETCHED.json").write_text(
                    json.dumps({"id": entry["id"], "fetched_utc": now_utc(), **body}, indent=2) + "\n",
                    encoding="utf-8")
        else:
            raise SystemExit(f"{entry['id']}: unknown kind {entry['kind']!r}")
        replace_folder(out, dest)


def check_entry(entry: dict, root: pathlib.Path | None = None) -> str | None:
    """None if the folder matches the manifest, else a message."""
    if is_snapshot(entry) and "tree_sha256" not in entry:
        return None  # not snapshotted yet; verify reports it as pending
    dest = (root or ROOT) / entry["dest"]
    if not dest.is_dir():
        if entry.get("local"):
            return None  # not committed: fetched by name where a test needs it
        return f"{entry['id']}: {entry['dest']} is missing (run: fetch {entry['id']})"
    if tree_hash(dest) != entry["tree_sha256"]:
        return f"{entry['id']}: {entry['dest']} does not match the manifest"
    return None


def selected(sources: list, ids: list, want) -> list:
    wanted = [e for e in sources if (not ids or e["id"] in ids) and want(e)]
    unknown = set(ids) - {e["id"] for e in sources}
    if unknown:
        raise SystemExit("unknown id: " + ", ".join(sorted(unknown)))
    return wanted


def command_verify(args) -> int:
    sources = load_manifest()
    problems = [m for m in (check_entry(e) for e in sources) if m]
    for message in problems:
        print(message)
    for entry in sources:
        if is_snapshot(entry) and "tree_sha256" not in entry:
            print(f"{entry['id']}: no snapshot yet (the snapshot workflow or `snapshot {entry['id']}` makes one)")
    if not problems:
        print("Third-party data matches the manifest.")
    return 1 if problems else 0


def is_stale_download(entry: dict, root: pathlib.Path | None = None) -> bool:
    """A local source whose folder is there and holds something else than the manifest says, as a
    build cache leaves one after the manifest has moved on."""
    return bool(entry.get("local")) and ((root or ROOT) / entry["dest"]).is_dir() \
        and check_entry(entry, root) is not None


def command_fetch(args) -> int:
    wanted = (lambda e: not is_snapshot(e)) if args.ids or args.stale else is_fetched_unasked
    entries = selected(load_manifest(), args.ids, wanted)
    if args.stale:
        entries = [e for e in entries if is_stale_download(e)]
    for entry in entries:
        if entry.get("local") and (ROOT / entry["dest"]).is_dir() and check_entry(entry) is None:
            print(f"{entry['id']} is already there")
            continue
        fetch_entry(entry)
        problem = check_entry(entry)
        if problem:
            raise SystemExit(problem + " after fetching: the source changed or the manifest is wrong")
        print(f"fetched {entry['id']}")
    return 0


def command_snapshot(args) -> int:
    sources = load_manifest()
    for entry in selected(sources, args.ids, is_snapshot):
        if args.dry_run:
            with tempfile.TemporaryDirectory() as tmp:
                fetch_entry(entry, dest=pathlib.Path(tmp) / "dry")
                record = json.loads((pathlib.Path(tmp) / "dry" / "FETCHED.json").read_text())
                size = sum(f.stat().st_size for f in (pathlib.Path(tmp) / "dry").rglob("*") if f.is_file())
            items = record.get("cells") or record.get("files") or []
            print(f"{entry['id']}: {len(items)} items, {size / 1048576:.1f} MiB unpacked")
            for item in items:
                print("  ", item.get("name") or item["url"], item.get("edition") or "", item.get("issued") or "",
                      f"{item['bytes'] / 1024:.0f} KiB")
            continue
        fetch_entry(entry)
        entry["tree_sha256"] = tree_hash(ROOT / entry["dest"])
        entry["snapshot_utc"] = now_utc()
        save_manifest(sources)
        print(f"snapshot {entry['id']}: {entry['dest']}. Review `git diff --stat`, then commit.")
    return 0


def content_hash(folder: pathlib.Path) -> str:
    """`tree_hash` without FETCHED.json, whose time differs at every download."""
    with tempfile.TemporaryDirectory() as tmp:
        copy = pathlib.Path(tmp) / "copy"
        shutil.copytree(folder, copy, ignore=shutil.ignore_patterns("FETCHED.json"))
        return tree_hash(copy)


def is_branch(url: str, ref: str) -> bool:
    return bool(git("ls-remote", url, f"refs/heads/{ref}"))


def pinned_release(entry: dict) -> tuple | None:
    """(repository URL, tag) of a source pinned to a release, or None."""
    if entry["kind"] == "git":
        return (entry["url"], entry["ref"]) if not is_branch(entry["url"], entry["ref"]) else None
    for spec in entry.get("files", []):
        found = re.match(r"https://raw\.githubusercontent\.com/([^/]+/[^/]+)/(v[0-9.]+)/", spec["url"])
        if found:
            return (f"https://github.com/{found[1]}.git", found[2])
    return None


def newer_release(url: str, tag: str) -> str | None:
    """The highest `vN.N.N` tag of a repository, if it is above `tag`."""
    def number(name: str) -> tuple:
        return tuple(int(part) for part in name[1:].split("."))

    if not re.fullmatch(r"v\d+(\.\d+)*", tag):
        return None
    out = git("ls-remote", "--tags", "--refs", url)
    names = [line.rsplit("/", 1)[-1] for line in out.splitlines()]
    best = max((n for n in names if re.fullmatch(r"v\d+(\.\d+)*", n)), key=number, default=tag)
    return best if number(best) > number(tag) else None


def file_hashes(folder: pathlib.Path) -> dict:
    """Relative path to SHA-256 of every file but FETCHED.json."""
    return {p.relative_to(folder).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest()
            for p in folder.rglob("*") if p.is_file() and p.name != "FETCHED.json"}


def fetched_cells(folder: pathlib.Path) -> dict:
    """The chart cells a folder's FETCHED.json records, by name."""
    record = folder / "FETCHED.json"
    if not record.is_file():
        return {}
    try:
        cells = json.loads(record.read_text(encoding="utf-8")).get("cells", [])
    except ValueError:
        return {}  # a record that cannot be read describes no cell
    return {cell["name"]: cell for cell in cells}


def listed(names: list, most: int = 20) -> str:
    text = ", ".join(f"`{name}`" for name in names[:most])
    return text + (f" and {len(names) - most} more" if len(names) > most else "")


def compare_url(url: str, old: str, new: str) -> str | None:
    """The web page that shows the commits between two of a repository's, if its host is known."""
    found = re.fullmatch(r"https://(github\.com|gitlab\.com)/(.+?)(?:\.git)?", url)
    if not found:
        return None
    middle = "-/compare" if found[1] == "gitlab.com" else "compare"
    return f"https://{found[1]}/{found[2]}/{middle}/{old}...{new}"


def describe(entry: dict, old: pathlib.Path, new: pathlib.Path, commit: str | None) -> list:
    """Markdown lines saying what differs between the folder held and the one just fetched."""
    lines = []
    if commit:
        span = f"`{entry['commit'][:7]}` to `{commit[:7]}`"
        link = compare_url(entry["url"], entry["commit"], commit)
        lines.append(f"- Upstream moved from {span}" + (f" ([commits]({link}))" if link else "") + ".")
    was, now = fetched_cells(old), fetched_cells(new)
    for name in sorted(was.keys() | now.keys()):
        before, after = was.get(name), now.get(name)
        if before is None:
            lines.append(f"- New chart `{name}`, edition {after['edition']}.")
        elif after is None:
            lines.append(f"- Chart `{name}` is gone.")
        elif before["edition"] != after["edition"]:
            lines.append(f"- Chart `{name}`: edition {before['edition']} to {after['edition']}, "
                         f"issued {after['issued']}.")
    held = file_hashes(old) if old.is_dir() else {}
    fresh = file_hashes(new)
    for label, names in (("added", sorted(fresh.keys() - held.keys())),
                         ("changed", sorted(n for n in fresh.keys() & held.keys() if fresh[n] != held[n])),
                         ("removed", sorted(held.keys() - fresh.keys()))):
        if names:
            lines.append(f"- {len(names)} file{'s' if len(names) > 1 else ''} {label}: {listed(names)}.")
    return lines


def pull_request_title(names: list) -> str:
    """Says what is updated: up to two sources by name."""
    if len(names) > 2:
        names = [*names[:2], f"{len(names) - 2} other source{'s' if len(names) > 3 else ''}"]
    if len(names) > 1:
        return f"Update {', '.join(names[:-1])} and {names[-1]}"
    return f"Update {names[0]}"


def pull_request_body(changes: list, newer: list) -> str:
    """The description, with the lines tools/check-pr.py asks for. `changes` is (name, lines) pairs."""
    body = ["Charter job: None", "Spec: none, third-party data", "Issues: none", "",
            "Newer upstream data for development and tests. No code changes.", "", "## What changed"]
    for name, lines in changes:
        body += ["", f"### {name}", "", *lines]
    body += ["", "## Before merging", "",
             "- A workflow opened this, so its checks start only when you approve them.",
             "- Merge if they pass. The tests read this data, so a failure means the code does not "
             "handle something in it.",
             "- The editions and dates in the folders' READMEs are not updated."]
    if newer:
        body += ["", "## Not included", "",
                 "These sources are pinned to a release and are moved by hand (each has an issue):", "",
                 *[f"- {line}" for line in newer]]
    return "\n".join(body) + "\n"


def refresh_entry(entry: dict, root: pathlib.Path) -> list | None:
    """Take what upstream changed into the folder and the entry. Returns what changed as Markdown
    lines, or None if the kept files are the same."""
    commit = None
    if entry["kind"] == "git":
        if not is_branch(entry["url"], entry["ref"]):
            return None
        commit = resolve_ref(entry["url"], entry["ref"])
        if commit == entry["commit"]:
            return None
    elif not is_snapshot(entry):
        return None
    dest = root / entry["dest"]
    with tempfile.TemporaryDirectory() as tmp:
        fresh = pathlib.Path(tmp) / "fresh"
        fetch_entry(entry, root=root, commit=commit, dest=fresh)
        if dest.is_dir() and content_hash(fresh) == content_hash(dest):
            return None
        lines = describe(entry, dest, fresh, commit)
        replace_folder(fresh, dest)
    entry["tree_sha256"] = tree_hash(dest)
    if commit:
        entry["commit"] = commit
    else:
        entry["snapshot_utc"] = now_utc()
    return lines


def command_refresh(args) -> int:
    sources = load_manifest()
    changes, newer_releases = [], []
    for entry in selected(sources, args.ids, lambda e: True):
        name = entry.get("name", entry["id"])
        lines = refresh_entry(entry, ROOT)
        if lines:
            save_manifest(sources)
            changes.append((name, lines))
            print(f"changed: {entry['id']}")
        release = pinned_release(entry)
        newer = newer_release(*release) if release else None
        if newer:
            newer_releases.append(f"{name}: {newer} is out, {release[1]} is held")
            print(f"newer release: {entry['id']} is at {release[1]}, {newer} is out")
    if changes and args.title_file:
        args.title_file.write_text(pull_request_title([n for n, _ in changes]) + "\n", encoding="utf-8")
    if changes and args.body_file:
        args.body_file.write_text(pull_request_body(changes, newer_releases), encoding="utf-8")
    return 0


def command_update(args) -> int:
    sources = load_manifest()
    entry = next((e for e in sources if e["id"] == args.id), None)
    if entry is None or entry["kind"] != "git":
        raise SystemExit("update works on git sources; edit the manifest for an http source")
    commit = resolve_ref(entry["url"], args.ref)
    fetch_entry(entry, commit=commit)
    entry.update(ref=args.ref, commit=commit, tree_sha256=tree_hash(ROOT / entry["dest"]))
    save_manifest(sources)
    print(f"{entry['id']} now at {args.ref} ({commit}). Review `git diff --stat`, then commit.")
    print("Also update the edition and date in the folder's README, and the folder name if it has the edition.")
    return 0


def main(argv: list | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command")
    sub.add_parser("verify").set_defaults(run=command_verify)
    fetch = sub.add_parser("fetch")
    fetch.add_argument("ids", nargs="*")
    fetch.add_argument("--stale", action="store_true",
                       help="only the local folders that are there and no longer match")
    fetch.set_defaults(run=command_fetch)
    snap = sub.add_parser("snapshot")
    snap.add_argument("ids", nargs="*")
    snap.add_argument("--dry-run", action="store_true", help="download to a temporary folder and report")
    snap.set_defaults(run=command_snapshot)
    refresh = sub.add_parser("refresh")
    refresh.add_argument("ids", nargs="*")
    refresh.add_argument("--title-file", type=pathlib.Path, help="write a pull request title here")
    refresh.add_argument("--body-file", type=pathlib.Path, help="write a pull request description here")
    refresh.set_defaults(run=command_refresh)
    update = sub.add_parser("update")
    update.add_argument("id")
    update.add_argument("--ref", required=True)
    update.set_defaults(run=command_update)
    args = parser.parse_args(argv)
    return (args.run if getattr(args, "run", None) else command_verify)(args)


if __name__ == "__main__":
    sys.exit(main())
