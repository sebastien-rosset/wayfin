#!/usr/bin/env python3
"""Find the fuzz packages and run the repository's checks and fuzzing over all of them (ADR-0023).

A fuzz package is `crates/<crate>/fuzz/Cargo.toml`; its targets are the `[[bin]]` entries in that
manifest. Nothing else lists them: add a package and CI, `mise run deny`, `mise run fuzz-build`
and the fuzz workflow pick it up. Run from the repository root:

    python3 tools/fuzz-targets.py list
    python3 tools/fuzz-targets.py matrix [--base REF] [--by-crate]   # JSON for the fuzz workflow
    python3 tools/fuzz-targets.py build                  # cargo check --locked on every package
    python3 tools/fuzz-targets.py deny                   # cargo deny on every package
    python3 tools/fuzz-targets.py run CRATE TARGET [SECONDS]
    python3 tools/fuzz-targets.py run-crate CRATE [SECONDS]   # every target of one crate

Tests: python3 -m unittest discover -s tools/tests
"""

from __future__ import annotations

import argparse
import json
import pathlib
import subprocess
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent


def packages(root: pathlib.Path = ROOT) -> list[tuple[str, list[str]]]:
    """(crate, [target, ...]) for every fuzz package, sorted by crate."""
    found = []
    for manifest in sorted(root.glob("crates/*/fuzz/Cargo.toml")):
        crate = manifest.parent.parent.name
        data = tomllib.loads(manifest.read_text())
        targets = sorted(b["name"] for b in data.get("bin", []) if "name" in b)
        found.append((crate, targets))
    return found


# Files that change how fuzzing runs: touching one of them runs every target.
INFRA = {".github/workflows/fuzz.yml", "tools/fuzz-targets.py", "mise.toml", "mise.fuzz.toml"}


def changed_files(base: str, root: pathlib.Path = ROOT) -> list[str]:
    """Files changed between `base` and HEAD (three-dot diff, like a pull request)."""
    return subprocess.run(
        ["git", "diff", "--name-only", f"{base}...HEAD"],
        cwd=root, capture_output=True, text=True, check=True,
    ).stdout.split()


def crates_to_fuzz(files: list[str]) -> set[str] | None:
    """Crates with a changed file, or None (meaning all) when a fuzzing infrastructure file changed."""
    crates = set()
    for path in files:
        if path in INFRA:
            return None
        parts = path.split("/")
        if len(parts) > 2 and parts[0] == "crates":
            crates.add(parts[1])
    return crates


def matrix(root: pathlib.Path = ROOT, base: str | None = None, by_crate: bool = False) -> dict:
    """GitHub matrix with one entry per fuzz target, or per crate with a timeout in minutes.

    With `base`, only changed crates (see INFRA).
    """
    wanted = crates_to_fuzz(changed_files(base, root)) if base else None
    found = [(c, t) for c, t in packages(root) if t and (wanted is None or c in wanted)]
    if by_crate:
        # 20 minutes for setup and builds, then 2 per target for a minute of fuzzing and its link.
        return {"include": [{"crate": c, "timeout": 20 + 2 * len(t)} for c, t in found]}
    return {"include": [{"crate": c, "target": target} for c, t in found for target in t]}


def fuzz_target(crate: str, target: str, seconds: int) -> int:
    return _run(
        ["cargo", "+nightly", "fuzz", "run", target, "--", f"-max_total_time={seconds}"],
        cwd=ROOT / "crates" / crate,
    )


def run_crate(crate: str, seconds: int, root: pathlib.Path = ROOT, fuzz=fuzz_target) -> int:
    """Fuzz every target of `crate` in turn; a failure does not stop the ones after it."""
    targets = dict(packages(root)).get(crate)
    if not targets:
        print(f"no fuzz targets for crate {crate}", file=sys.stderr)
        return 2
    failed = []
    for target in targets:
        print(f"::group::{crate}/{target}", flush=True)
        if fuzz(crate, target, seconds) != 0:
            failed.append(target)
        print("::endgroup::", flush=True)
    for target in failed:
        print(f"::error::fuzz target {crate}/{target} failed", flush=True)
    return 1 if failed else 0


def _run(cmd: list[str], cwd: pathlib.Path = ROOT) -> int:
    print("+", " ".join(cmd), f"(in {cwd.relative_to(ROOT) if cwd != ROOT else '.'})", flush=True)
    return subprocess.run(cmd, cwd=cwd).returncode


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("list")
    m = sub.add_parser("matrix")
    m.add_argument("--base", help="only crates changed since this ref")
    m.add_argument("--by-crate", action="store_true", help="one entry per crate")
    sub.add_parser("build")
    sub.add_parser("deny")
    r = sub.add_parser("run")
    r.add_argument("crate")
    r.add_argument("target")
    r.add_argument("seconds", nargs="?", type=int, default=60)
    c = sub.add_parser("run-crate")
    c.add_argument("crate")
    c.add_argument("seconds", nargs="?", type=int, default=60)
    args = parser.parse_args(argv)

    if args.command == "list":
        for crate, targets in packages():
            print(crate, *targets)
        return 0
    if args.command == "matrix":
        print(json.dumps(matrix(base=args.base, by_crate=args.by_crate)))
        return 0
    if args.command in ("build", "deny"):
        pkgs = packages()
        if not pkgs:
            print("no fuzz packages found", file=sys.stderr)
        failed = 0
        for crate, _ in pkgs:
            manifest = f"crates/{crate}/fuzz/Cargo.toml"
            cmd = (
                ["cargo", "check", "--locked", "--manifest-path", manifest]
                if args.command == "build"
                else ["cargo", "deny", "--manifest-path", manifest, "check"]
            )
            failed |= _run(cmd) != 0
        return 1 if failed else 0
    if args.command == "run-crate":
        return run_crate(args.crate, args.seconds)
    # run
    known = dict(packages())
    if args.target not in known.get(args.crate, []):
        print(f"no fuzz target {args.crate}/{args.target}; known: {known}", file=sys.stderr)
        return 2
    return fuzz_target(args.crate, args.target, args.seconds)


if __name__ == "__main__":
    sys.exit(main())
