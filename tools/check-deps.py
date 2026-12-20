#!/usr/bin/env python3
"""Enforce crate boundaries (ADR-0003, ADR-0014) and the external dependency allowlist.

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
    "geodesy": set(),
    "navcore": {"engine-api", "geodesy"},
    "head": {"engine-api", "engine"},
    "plugin-host": {"engine-api"},
}
# External crates restricted to one workspace crate.
RESTRICTED_EXTERNAL = {"gdal": "chart-compiler", "gdal-sys": "chart-compiler"}
# Workspace crates only the listed crates may depend on.
RESTRICTED_INTERNAL = {"chart-render": {"engine"}}

# ADR-0014: core crates are pure logic, testable without a UI, a window or a GPU. They may not
# reach any of the crates below, directly or transitively, through any kind of dependency
# (normal, build or dev), and may not depend on the engine assembly or the renderer.
CORE = {"engine-api", "geodesy", "navcore", "ingest", "chart", "envstore", "route"}
CORE_FORBIDDEN_INTERNAL = {"chart-render", "engine", "head", "plugin-host", "chart-compiler"}
CORE_FORBIDDEN_PREFIXES = (
    # GPU and graphics
    "wgpu", "naga", "ash", "vulkano", "metal", "glow", "glutin", "khronos-egl", "gpu-alloc",
    "gpu-descriptor", "d3d12", "windows-d3d", "vello", "femtovg", "skia", "tiny-skia",
    "maplibre",
    # Windowing and UI toolkits
    "winit", "raw-window-handle", "softbuffer", "tao", "tauri", "slint", "i-slint", "egui",
    "eframe", "iced", "gtk", "gdk", "glib", "qt", "cxx-qt", "sdl2", "sdl3", "fltk", "druid",
    "xilem", "masonry", "floem", "dioxus", "makepad", "smithay-client-toolkit", "wayland-client",
    "x11rb", "x11-dl", "objc2-app-kit", "objc2-ui-kit", "cocoa",
    # Browser bindings
    "web-sys", "wasm-bindgen",
)


def forbidden_external(name: str) -> bool:
    return any(name == p or name.startswith(p + "-") or name.startswith(p + "_")
               for p in CORE_FORBIDDEN_PREFIXES)


def load_allowlist() -> set[str]:
    path = ROOT / "tools" / "allowed-deps.txt"
    names = set()
    for line in path.read_text().splitlines():
        line = line.split("#", 1)[0].strip()
        if line:
            names.add(line)
    return names


def check_core_closure(meta: dict, members: set[str], errors: list[str]) -> None:
    """Walk the resolved graph from each core crate and reject forbidden crates (ADR-0014)."""
    names = {p["id"]: p["name"] for p in meta["packages"]}
    # Edges as (dependency id, dev_only). Dev-dependencies count for the crate that declares
    # them (its tests must stay UI-free too) but are not inherited by crates that depend on it.
    graph = {
        n["id"]: [
            (d["pkg"], all(k["kind"] == "dev" for k in d.get("dep_kinds", [])) and
             bool(d.get("dep_kinds")))
            for d in n["deps"]
        ]
        for n in meta["resolve"]["nodes"]
    }
    ids = {names[i]: i for i in graph if names[i] in members}
    for core in sorted(CORE & set(ids)):
        seen, stack, parent = {ids[core]}, [ids[core]], {}
        while stack:
            node = stack.pop()
            for dep, dev_only in graph.get(node, []):
                if dev_only and node != ids[core]:
                    continue
                if dep in seen:
                    continue
                seen.add(dep)
                parent[dep] = node
                stack.append(dep)
                dep_name = names[dep]
                bad = (dep_name in CORE_FORBIDDEN_INTERNAL if dep_name in members
                       else forbidden_external(dep_name))
                if bad:
                    path, cur = [dep_name], dep
                    while cur in parent:
                        cur = parent[cur]
                        path.append(names[cur])
                    errors.append(
                        f"core crate {core} reaches {dep_name} "
                        f"({' -> '.join(reversed(path))}); core crates must stay free of "
                        "UI, windowing and GPU code (ADR-0014)"
                    )


def main() -> int:
    meta = json.loads(
        subprocess.check_output(["cargo", "metadata", "--format-version", "1"], cwd=ROOT)
    )
    members = {p["name"] for p in meta["packages"] if p["id"] in meta["workspace_members"]}
    allowlist = load_allowlist()
    errors = []

    for pkg in meta["packages"]:
        if pkg["id"] not in meta["workspace_members"]:
            continue
        name = pkg["name"]
        internal, external = set(), set()
        for dep in pkg["dependencies"]:
            (internal if dep["name"] in members else external).add(dep["name"])

        for dep, allowed in RESTRICTED_INTERNAL.items():
            if dep in internal and name not in allowed:
                errors.append(f"{name} depends on {dep}; only {sorted(allowed)} may")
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

    check_core_closure(meta, members, errors)

    if errors:
        print("Dependency rule violations:")
        for e in errors:
            print(f"  - {e}")
        return 1
    print(f"Dependency rules OK ({len(members)} crates).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
