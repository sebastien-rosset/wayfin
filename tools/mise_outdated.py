#!/usr/bin/env python3
"""Lists the tools of mise.toml and of every mise.<env>.toml that have a newer release, and with
`--write` puts the new versions in those files. Dependabot has no mise ecosystem (ADR-0024).

Rust is left out: rust-toolchain.toml pins it, and Dependabot updates that file. Run `mise run lock`
after `--write`.
"""

import json
import os
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def environments() -> list[str]:
    """The names of the mise.<env>.toml files."""
    return sorted(path.name.split(".")[1] for path in ROOT.glob("mise.*.toml"))


def outdated() -> dict:
    env = dict(os.environ, MISE_ENV=",".join(environments()))
    done = subprocess.run(
        ["mise", "outdated", "--bump", "--json"],
        cwd=ROOT, env=env, text=True, capture_output=True, check=True,
    )
    # mise only warns about a tool whose releases it cannot fetch, which would read as "current".
    if "Could not check" in done.stderr:
        sys.exit(done.stderr)
    return json.loads(done.stdout or "{}")


def bumped(text: str, name: str, old: str, new: str) -> str:
    """`text` with the version of the tool `name` changed from `old` to `new`."""
    line = rf'^("?{re.escape(name)}"?[ \t]*=[ \t]*"){re.escape(old)}"'
    text, count = re.subn(line, lambda m: f'{m[1]}{new}"', text, flags=re.MULTILINE)
    if count == 0:  # a tool with options: `version` in its `[tools.<name>]` table
        table = rf'^(\[tools\."?{re.escape(name)}"?\]\n(?:(?!\[).*\n)*?version[ \t]*=[ \t]*"){re.escape(old)}"'
        text, count = re.subn(table, lambda m: f'{m[1]}{new}"', text, flags=re.MULTILINE)
    if count != 1:
        raise ValueError(f"{name} = \"{old}\" is on {count} lines, not one")
    return text


def main() -> int:
    write = sys.argv[1:] == ["--write"]
    for name, tool in sorted(outdated().items()):
        path = pathlib.Path(tool["source"]["path"])
        if not re.fullmatch(r"mise(\.\w+)?\.toml", path.name):
            continue
        # What was looked at, so a run that finds nothing can be checked.
        print(f"checked {name} {tool['requested']}: latest {tool.get('latest')}", file=sys.stderr)
        if not tool.get("bump"):
            continue
        print(f"{name}: {tool['requested']} -> {tool['bump']} ({path.name})")
        if write:
            text = path.read_text(encoding="utf-8")
            path.write_text(bumped(text, name, tool["requested"], tool["bump"]), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
