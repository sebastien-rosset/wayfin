#!/usr/bin/env python3
"""Fetch, verify and update the third-party data in third-party-data/ (see its README).

The manifest `third-party-data/sources.json` pins every source: where it comes from, the exact
commit (git sources) or SHA-256 (url sources), and the SHA-256 of the resulting folder. So a
build can always recreate the same files, and an update is an explicit, reviewable change.

    python3 tools/fetch_third_party_data.py verify            # offline: folders match the manifest
    python3 tools/fetch_third_party_data.py fetch [id ...]    # download the pinned version
    python3 tools/fetch_third_party_data.py update ID --ref REF   # move a git source to REF

`update` rewrites the manifest and the folder; review `git diff --stat` and commit. Only the
Python standard library and `git` are used.
"""

import argparse
import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile
import urllib.request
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


def load_manifest(path: pathlib.Path = MANIFEST) -> list:
    return json.loads(path.read_text(encoding="utf-8"))["sources"]


def save_manifest(sources: list, path: pathlib.Path = MANIFEST) -> None:
    path.write_text(json.dumps({"sources": sources}, indent=2) + "\n", encoding="utf-8")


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


def fetch_entry(entry: dict, root: pathlib.Path = ROOT, commit: str | None = None) -> None:
    dest = root / entry["dest"]
    with tempfile.TemporaryDirectory() as tmp:
        work = pathlib.Path(tmp)
        if entry["kind"] == "git":
            checkout_git(entry["url"], commit or entry["commit"], work / "src")
            replace_folder(work / "src" / entry.get("subdir", "."), dest)
        elif entry["kind"] == "url":
            data = urllib.request.urlopen(entry["url"]).read()  # noqa: S310 (pinned by hash)
            if hashlib.sha256(data).hexdigest() != entry["sha256"]:
                raise SystemExit(f"{entry['id']}: the download does not match its pinned SHA-256")
            archive = work / "download"
            archive.write_bytes(data)
            out = work / "out"
            if entry.get("unzip"):
                zipfile.ZipFile(archive).extractall(out)
            else:
                out.mkdir()
                shutil.copy(archive, out / pathlib.PurePosixPath(entry["url"]).name)
            replace_folder(out, dest)
        else:
            raise SystemExit(f"{entry['id']}: unknown kind {entry['kind']!r}")


def check_entry(entry: dict, root: pathlib.Path = ROOT) -> str | None:
    """None if the folder matches the manifest, else a message."""
    dest = root / entry["dest"]
    if not dest.is_dir():
        return f"{entry['id']}: {entry['dest']} is missing (run: fetch {entry['id']})"
    if tree_hash(dest) != entry["tree_sha256"]:
        return f"{entry['id']}: {entry['dest']} does not match the manifest"
    return None


def command_verify(args) -> int:
    problems = [m for m in (check_entry(e) for e in load_manifest()) if m]
    for message in problems:
        print(message)
    if not problems:
        print("Third-party data matches the manifest.")
    return 1 if problems else 0


def command_fetch(args) -> int:
    sources = load_manifest()
    wanted = [e for e in sources if not args.ids or e["id"] in args.ids]
    if args.ids and len(wanted) != len(set(args.ids)):
        raise SystemExit("unknown id in " + ", ".join(args.ids))
    for entry in wanted:
        fetch_entry(entry)
        problem = check_entry(entry)
        if problem:
            raise SystemExit(problem + " after fetching: the source changed or the manifest is wrong")
        print(f"fetched {entry['id']}")
    return 0


def command_update(args) -> int:
    sources = load_manifest()
    entry = next((e for e in sources if e["id"] == args.id), None)
    if entry is None or entry["kind"] != "git":
        raise SystemExit("update works on git sources; edit the manifest for a url source")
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
    fetch.set_defaults(run=command_fetch)
    update = sub.add_parser("update")
    update.add_argument("id")
    update.add_argument("--ref", required=True)
    update.set_defaults(run=command_update)
    args = parser.parse_args(argv)
    return (args.run if getattr(args, "run", None) else command_verify)(args)


if __name__ == "__main__":
    sys.exit(main())
