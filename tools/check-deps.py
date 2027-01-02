#!/usr/bin/env python3
"""Enforce crate boundaries (ADR-0003, ADR-0014) and the external dependency allowlist.

Run from the repository root:  python3 tools/check-deps.py [--root PATH]

Needs Cargo.lock to be current and the dependencies' manifests downloaded (`cargo fetch`).
Tests: python3 -m unittest discover -s tools/tests
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import subprocess
import sys
from dataclasses import dataclass

# Crates nothing may depend on.
LEAVES = {"cli", "head", "head-android", "plugin-host", "chart-compiler"}
# A platform's entry point is the one crate that may depend on the app's screens (ADR-0056).
SHELLS = {"head-android": "head"}
# Crates whose internal dependencies are restricted to an explicit set.
ALLOWED_INTERNAL = {
    "config": set(),
    "engine-api": {"config", "geodesy"},
    "geodesy": set(),
    "timezones": {"geodesy"},
    "mapview": {"engine-api", "geodesy"},
    "cli": {"engine-api", "engine", "signalk", "chart-render"},
    "mail": set(),
    "secrets": set(),
    "signalk": {"engine-api"},
    "navcore": {"config", "engine-api", "geodesy"},
    "head": {"engine-api", "engine", "chart-render", "mapview"},
    "head-android": {"head"},
    "plugin-host": {"engine-api"},
}
# What a crate of the list above may also use in its tests: the tool's tests make the data it prints.
ALLOWED_INTERNAL_DEV = {"cli": {"geodesy", "ingest", "navcore"}}
# External crates restricted to one workspace crate.
RESTRICTED_EXTERNAL = {"gdal": "chart-compiler", "gdal-sys": "chart-compiler"}
# Workspace crates only the listed crates may depend on (ADR-0014).
RESTRICTED_INTERNAL = {
    "chart-render": {"cli", "head"},
    "database": {"chart-compiler", "engine"},
    "mail": {"engine"},
    "secrets": {"chart-compiler", "engine"},
}
# The same, for dev-dependencies only: the engine draws in its conformance tests.
RESTRICTED_INTERNAL_DEV = {
    "chart-render": {"cli", "engine", "head"},
    "database": {"chart-compiler", "engine"},
    "mail": {"engine"},
    "secrets": {"chart-compiler", "engine"},
}
# Crates that must build with no GPU, windowing or UI crate, whatever their tests use (ADR-0003).
HEADLESS = {"engine"}

# ADR-0014: core crates are pure logic, testable without a UI, a window or a GPU.
CORE = {
    "config", "engine-api", "geodesy", "navcore", "ingest", "chart", "envstore", "route", "timezones",
    "s100-grid", "mapview", "mail",
}
CORE_FORBIDDEN_INTERNAL = {"chart-render", "engine", "head", "plugin-host", "chart-compiler"}
# Checked over each core crate's full tree on native targets, with all its features on.
CORE_FORBIDDEN = (
    # GPU and graphics
    "wgpu", "naga", "ash", "vulkano", "metal", "gl", "glow", "glium", "glutin", "glfw",
    "khronos-egl", "gpu-alloc", "gpu-descriptor", "d3d12", "vello", "femtovg", "skia",
    "tiny-skia", "cairo-rs", "core-graphics", "maplibre", "bevy",
    # Windowing and UI toolkits
    "winit", "raw-window-handle", "softbuffer", "minifb", "tao", "wry", "tauri", "slint",
    "i-slint", "egui", "eframe", "iced", "gtk", "gtk4", "gdk", "gdk4", "qt", "cxx-qt", "sdl2",
    "sdl3", "fltk", "druid", "xilem", "masonry", "floem", "dioxus", "makepad",
    "smithay-client-toolkit", "wayland-client", "wayland-backend", "wayland-sys", "x11",
    "x11rb", "x11-dl", "xcb", "objc2-app-kit", "objc2-ui-kit", "cocoa",
)
# Crates whose names start like a forbidden family but are unrelated.
CORE_FORBIDDEN_EXCEPTIONS = {"iced-x86", "metal-io"}
# Browser bindings: forbidden as direct dependencies of core crates on any target. They may
# appear transitively on wasm32 through ordinary crates (time zones, random numbers); the web
# build of the core goes through a separate binding crate (ADR-0014).
BROWSER_BINDINGS = {"wasm-bindgen", "web-sys", "js-sys"}
# Native targets the core must build for. wasm32 is deliberately excluded (see above).
NATIVE_TARGETS = (
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-apple-darwin",
    "aarch64-apple-ios",
    "aarch64-linux-android",
)


class CheckError(Exception):
    """A problem running the check itself (not a rule violation)."""


def forbidden_external(name: str) -> bool:
    if name in CORE_FORBIDDEN_EXCEPTIONS:
        return False
    stem = name.replace("_", "-")
    return any(stem == p or stem.startswith(p + "-") for p in CORE_FORBIDDEN)


def run(cmd: list[str], root: pathlib.Path) -> str:
    try:
        out = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
    except FileNotFoundError as e:
        raise CheckError(f"cannot run {cmd[0]}: {e}") from e
    if out.returncode != 0:
        raise CheckError(
            f"`{' '.join(cmd)}` failed:\n{out.stderr.strip()}\n"
            "If dependencies are missing, run `cargo fetch` first. If Cargo.lock is out of "
            "date, run `cargo update -w` and commit it."
        )
    return out.stdout


@dataclass
class Workspace:
    root: pathlib.Path
    members: dict[str, dict]  # name -> package metadata (from --no-deps)

    def is_internal_dep(self, dep: dict) -> bool:
        """A dependency is internal only if it is a path dependency on a workspace member."""
        path = dep.get("path")
        if not path or dep["name"] not in self.members:
            return False
        member_dir = pathlib.Path(self.members[dep["name"]]["manifest_path"]).parent
        return pathlib.Path(path).resolve() == member_dir.resolve()

    def is_internal_tree_node(self, name: str, path: str | None) -> bool:
        if not path or name not in self.members:
            return False
        member_dir = pathlib.Path(self.members[name]["manifest_path"]).parent
        return pathlib.Path(path).resolve() == member_dir.resolve()


def load_workspace(root: pathlib.Path) -> Workspace:
    meta = json.loads(run(["cargo", "metadata", "--format-version", "1", "--no-deps",
                           "--locked"], root))
    members = {p["name"]: p for p in meta["packages"] if p["id"] in meta["workspace_members"]}
    return Workspace(root, members)


def load_allowlist(root: pathlib.Path) -> set[str]:
    names = set()
    for line in (root / "tools" / "allowed-deps.txt").read_text().splitlines():
        line = line.split("#", 1)[0].strip()
        if line:
            names.add(line)
    return names


TREE_LINE = re.compile(r"^(\d+)(\S+) v\S+(?: \(([^)]*)\))?(?: \(\*\))?$")


def tree(root: pathlib.Path, crate: str, target: str,
         edges: str = "normal,build,dev") -> list[tuple[int, str, str | None]]:
    """(depth, name, path or None) for each line of `cargo tree` for one crate and target."""
    out = run(["cargo", "tree", "--locked", "-p", crate, "--all-features", "-e",
               edges, "--target", target, "--prefix", "depth"], root)
    rows = []
    for line in out.splitlines():
        m = TREE_LINE.match(line.strip())
        if m:
            path = m.group(3)
            if path in ("proc-macro", "*") or (path and not path.startswith("/")
                                               and ":" not in path[:3]):
                path = None
            rows.append((int(m.group(1)), m.group(2), path))
    return rows


def check_core(ws: Workspace, errors: list[str]) -> None:
    for core in sorted(CORE & set(ws.members)):
        reported: set[str] = set()
        for target in NATIVE_TARGETS:
            stack: list[str] = []
            skip_below: int | None = None
            for depth, name, path in tree(ws.root, core, target):
                if skip_below is not None and depth > skip_below:
                    continue
                skip_below = None
                del stack[depth:]
                stack.append(name)
                if depth == 0:
                    continue
                internal = ws.is_internal_tree_node(name, path)
                bad = (name in CORE_FORBIDDEN_INTERNAL) if internal else forbidden_external(name)
                if bad:
                    skip_below = depth  # one report per forbidden crate, not its whole subtree
                    if name not in reported:
                        reported.add(name)
                        errors.append(
                            f"core crate {core} reaches {name} ({' -> '.join(stack)}) "
                            f"on {target}; core crates must stay free of UI, windowing, GPU "
                            "and browser code (ADR-0014)"
                        )
        for dep in ws.members[core]["dependencies"]:
            if dep["name"] in BROWSER_BINDINGS and not ws.is_internal_dep(dep):
                errors.append(
                    f"core crate {core} depends directly on {dep['name']}; browser bindings "
                    "belong in a separate binding crate (ADR-0014)"
                )


def check_headless(ws: Workspace, errors: list[str]) -> None:
    for crate in sorted(HEADLESS & set(ws.members)):
        reported: set[str] = set()
        for target in NATIVE_TARGETS:
            stack: list[str] = []
            for depth, name, path in tree(ws.root, crate, target, "normal,build"):
                del stack[depth:]
                stack.append(name)
                if depth and name not in reported and not ws.is_internal_tree_node(name, path) \
                        and forbidden_external(name):
                    reported.add(name)
                    errors.append(
                        f"{crate} reaches {name} ({' -> '.join(stack)}) on {target}; it must build "
                        "with no GPU, windowing or UI crate (ADR-0003)"
                    )


def check_members(ws: Workspace, allowlist: set[str], errors: list[str]) -> None:
    for name, pkg in sorted(ws.members.items()):
        internal, external, shipped = set(), set(), set()
        for dep in pkg["dependencies"]:
            (internal if ws.is_internal_dep(dep) else external).add(dep["name"])
            if ws.is_internal_dep(dep) and dep.get("kind") != "dev":
                shipped.add(dep["name"])

        for dep, allowed in RESTRICTED_INTERNAL.items():
            used = dep in shipped and name not in allowed
            tested = dep in internal and name not in RESTRICTED_INTERNAL_DEV[dep]
            if used or tested:
                errors.append(f"{name} depends on {dep}; only {sorted(allowed)} may")
        for leaf in sorted(internal & LEAVES - {SHELLS.get(name)}):
            errors.append(f"{name} depends on {leaf}, which nothing may depend on")
        if name in ALLOWED_INTERNAL:
            extra = (internal - ALLOWED_INTERNAL[name]
                     - (ALLOWED_INTERNAL_DEV.get(name, set()) - shipped))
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


def check(root: pathlib.Path) -> list[str]:
    ws = load_workspace(root)
    errors: list[str] = []
    check_members(ws, load_allowlist(root), errors)
    check_core(ws, errors)
    check_headless(ws, errors)
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=pathlib.Path,
                        default=pathlib.Path(__file__).resolve().parent.parent)
    args = parser.parse_args()
    try:
        errors = check(args.root)
    except CheckError as e:
        print(f"Dependency check could not run: {e}", file=sys.stderr)
        return 2
    if errors:
        print("Dependency rule violations:")
        for e in errors:
            print(f"  - {e}")
        return 1
    print("Dependency rules OK.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
