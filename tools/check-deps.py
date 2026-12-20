#!/usr/bin/env python3
"""Enforce crate boundaries (ADR-0003) and the external dependency allowlist.

Run from the repository root: python3 tools/check-deps.py
"""

import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

# Crates nothing may depend on.
LEAVES = {"head", "plugin-host", "chart-compiler"}
# Crates whose internal dependencies are restricted to an explicit set.
ALLOWED_INTERNAL = {
    "engine-api": set(),
    "navcore": {"engine-api"},
    "head": {"engine-api", "engine"},
    "plugin-host": {"engine-api"},
}
# External crates restricted to one workspace crate.
RESTRICTED_EXTERNAL = {"gdal": "chart-compiler", "gdal-sys": "chart-compiler"}


def load_allowlist() -> set[str]:
    path = ROOT / "tools" / "allowed-deps.txt"
    names = set()
    for line in path.read_text().splitlines():
        line = line.split("#", 1)[0].strip()
        if line:
            names.add(line)
    return names


def main() -> int:
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--no-deps"], cwd=ROOT
        )
    )
    members = {p["name"] for p in meta["packages"]}
    allowlist = load_allowlist()
    errors = []

    for pkg in meta["packages"]:
        name = pkg["name"]
        internal, external = set(), set()
        for dep in pkg["dependencies"]:
            (internal if dep["name"] in members else external).add(dep["name"])

        for leaf in internal & LEAVES:
            errors.append(f"{name} depends on {leaf}, which nothing may depend on")
        if name in ALLOWED_INTERNAL:
            extra = internal - ALLOWED_INTERNAL[name]
            if extra:
                errors.append(f"{name} may not depend on {sorted(extra)}")
        for ext in sorted(external):
            owner = RESTRICTED_EXTERNAL.get(ext)
            if owner and name != owner:
                errors.append(f"{name} depends on {ext}; only {owner} may")
            if ext not in allowlist:
                errors.append(
                    f"{name} depends on {ext}, which is not in tools/allowed-deps.txt "
                    "(add it with a decision record)"
                )

    if errors:
        print("Dependency rule violations:")
        for e in errors:
            print(f"  - {e}")
        return 1
    print(f"Dependency rules OK ({len(members)} crates).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
