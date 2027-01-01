#!/usr/bin/env python3
"""Build the Android app (SPEC-0291) with the SDK's own tools: no Gradle.

Needs ANDROID_HOME (a platform and build tools), ANDROID_NDK_HOME and a JDK. Writes
target/android/app.apk, signed with a key made for this machine, to install with
`adb install`. Arm 64-bit only.
"""

from __future__ import annotations

import os
import pathlib
import shutil
import subprocess
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = "aarch64-linux-android"
API = 26
# Slint's Skia comes built against the C++ library of this NDK. An older one lacks a symbol, and
# the app then closes at start.
NDK = 30


def run(*command: object, **options: object) -> None:
    subprocess.run([str(part) for part in command], check=True, **options)


def needed(name: str) -> pathlib.Path:
    value = os.environ.get(name)
    if not value:
        sys.exit(f"build_apk: set {name}")
    return pathlib.Path(value)


def newest(directory: pathlib.Path) -> pathlib.Path:
    """The entry of a directory with the highest version in its name."""
    def version(path: pathlib.Path) -> list[int]:
        return [int(part) for part in path.name.split("-")[-1].split(".") if part.isdigit()]

    entries = sorted(directory.glob("*"), key=version)
    if not entries:
        sys.exit(f"build_apk: nothing in {directory}")
    return entries[-1]


def main() -> None:
    sdk, ndk = needed("ANDROID_HOME"), needed("ANDROID_NDK_HOME")
    revision = (ndk / "source.properties").read_text().partition("Pkg.Revision = ")[2]
    if int(revision.split(".")[0] or 0) < NDK:
        sys.exit(f"build_apk: ANDROID_NDK_HOME must be NDK r{NDK} or later")
    tools = newest(sdk / "build-tools")
    platform = newest(sdk / "platforms") / "android.jar"
    llvm = newest(ndk / "toolchains" / "llvm" / "prebuilt") / "bin"
    linker = llvm / f"{TARGET}{API}-clang"
    under = TARGET.replace("-", "_")
    environment = os.environ | {
        f"CC_{under}": str(linker),
        f"CXX_{under}": f"{linker}++",
        f"AR_{under}": str(llvm / "llvm-ar"),
        f"CARGO_TARGET_{under.upper()}_LINKER": str(linker),
        # A symbol that the phone would not find fails the build instead.
        f"CARGO_TARGET_{under.upper()}_RUSTFLAGS": "-C link-arg=-Wl,--no-undefined",
    }
    run("cargo", "build", "--release", "-p", "head-android", "--target", TARGET,
        cwd=ROOT, env=environment)

    out = ROOT / "target" / "android"
    shutil.rmtree(out, ignore_errors=True)
    assets, libraries = out / "assets", out / "lib" / "arm64-v8a"
    assets.mkdir(parents=True)
    libraries.mkdir(parents=True)
    world = ROOT / "target" / "world-map.bin"
    if not world.exists():
        run(sys.executable, ROOT / "tools" / "build_world_map.py", world)
    shutil.copy(world, assets)
    library = libraries / "libhead_android.so"
    run(llvm / "llvm-strip", "-o", library,
        ROOT / "target" / TARGET / "release" / "libhead_android.so")

    unsigned, aligned, apk = out / "unsigned.apk", out / "aligned.apk", out / "app.apk"
    android = ROOT / "crates" / "head-android" / "android"
    resources = out / "resources.zip"
    run(tools / "aapt2", "compile", "--dir", android / "res", "-o", resources)
    run(tools / "aapt2", "link", "-o", unsigned, "-I", platform, "-A", assets, "--manifest",
        android / "AndroidManifest.xml", resources)
    with zipfile.ZipFile(unsigned, "a", zipfile.ZIP_DEFLATED) as package:
        package.write(library, "lib/arm64-v8a/libhead_android.so")
    run(tools / "zipalign", "-f", "4", unsigned, aligned)

    key = ROOT / "target" / "android-debug.keystore"
    if not key.exists():
        run("keytool", "-genkeypair", "-keystore", key, "-storepass", "android", "-keypass",
            "android", "-alias", "debug", "-keyalg", "RSA", "-keysize", "2048", "-validity",
            "10000", "-dname", "CN=Debug")
    run(tools / "apksigner", "sign", "--ks", key, "--ks-pass", "pass:android", "--out", apk,
        aligned)
    print(f"{apk}: {apk.stat().st_size} bytes")


if __name__ == "__main__":
    main()
