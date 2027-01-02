#!/usr/bin/env python3
"""Lists the tools of mise.toml and of every mise.<env>.toml that have a newer release, and with
`--write` puts the new versions in those files. Dependabot has no mise ecosystem (ADR-0024).

The Android SDK packages of a file are options of a tool, which mise does not check: they are
compared with Google's list of packages, stable releases only.

Rust is left out: rust-toolchain.toml pins it, and Dependabot updates that file. Run `mise run lock`
after `--write`.
"""

import json
import os
import pathlib
import re
import subprocess
import sys
import tomllib
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
ANDROID_PACKAGES = "https://dl.google.com/android/repository/repository2-3.xml"
# A release's name: release candidates, betas and extension levels do not match.
ANDROID_VERSIONS = {
    "platforms": r"android-(\d+(?:\.\d+)?)",
    "build-tools": r"(\d+\.\d+\.\d+)",
    "ndk": r"(\d+\.\d+\.\d+)",
}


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


def newest_android(listing: str) -> dict[str, str]:
    """The highest stable version of each kind of package in Google's list."""
    found: dict[str, list[str]] = {kind: [] for kind in ANDROID_VERSIONS}
    for path, body in re.findall(r'<remotePackage path="([^"]+)"(.*?)</remotePackage>', listing, re.S):
        kind, _, name = path.partition(";")
        version = re.fullmatch(ANDROID_VERSIONS.get(kind, "(?!)"), name)
        if version and 'channelRef ref="channel-0"' in body:
            found[kind].append(version[1])
    missing = [kind for kind, versions in found.items() if not versions]
    if missing:  # a changed format must not read as "current"
        sys.exit(f"mise_outdated: no {', '.join(missing)} in {ANDROID_PACKAGES}")
    return {kind: max(v, key=lambda x: [int(n) for n in x.split(".")]) for kind, v in found.items()}


def android_packages(write: bool) -> None:
    newest = None
    for path in sorted(ROOT.glob("mise*.toml")):
        text = path.read_text(encoding="utf-8")
        sdk = tomllib.loads(text).get("tools", {}).get("android-sdk")
        if not isinstance(sdk, dict):
            continue
        if newest is None:
            with urllib.request.urlopen(ANDROID_PACKAGES, timeout=60) as response:
                newest = newest_android(response.read().decode("utf-8"))
        for package in sdk.get("packages", []):
            kind, _, name = package.partition(";")
            if kind not in ANDROID_VERSIONS:
                continue
            old = name.removeprefix("android-")
            print(f"checked {package}: latest {newest[kind]}", file=sys.stderr)
            if [int(n) for n in newest[kind].split(".")] <= [int(n) for n in old.split(".")]:
                continue
            new = name.replace(old, newest[kind])
            print(f"{kind}: {old} -> {newest[kind]} ({path.name})")
            # The NDK's version is also in the path that `ANDROID_NDK_HOME` names.
            text = text.replace(f"{kind};{name}", f"{kind};{new}")
            text = text.replace(f"/{kind}/{name}", f"/{kind}/{new}")
        if write:
            path.write_text(text, encoding="utf-8")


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
    android_packages(write)
    return 0


if __name__ == "__main__":
    sys.exit(main())
