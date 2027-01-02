#!/usr/bin/env python3
"""Installs into ANDROID_HOME the packages of ANDROID_SDK_PACKAGES that are not there, with
Google's Android CLI (mise.android.toml). Installed packages are left alone.
"""

from __future__ import annotations

import os
import pathlib
import shutil
import subprocess
import sys


def missing(sdk: pathlib.Path, packages: list[str]) -> list[str]:
    """The packages with no `package.xml`, which the CLI writes when a package is complete."""
    return [name for name in packages if not (sdk / name / "package.xml").is_file()]


def main() -> None:
    home, packages = os.environ.get("ANDROID_HOME"), os.environ.get("ANDROID_SDK_PACKAGES", "").split()
    if not home or not packages:
        sys.exit("android_sdk: run with MISE_ENV=android (mise.android.toml)")
    sdk = pathlib.Path(home)
    wanted = missing(sdk, packages)
    if not wanted:
        return
    # The CLI accepts the licences without asking, so ask here.
    if os.environ.get("ANDROID_SDK_ACCEPT_LICENSES") not in ("1", "true"):
        sys.exit(
            "android_sdk: installing Android SDK packages requires accepting Google's licences "
            "(https://developer.android.com/studio/terms). If you accept them, set "
            "ANDROID_SDK_ACCEPT_LICENSES=1 and run `mise install` again."
        )
    android = shutil.which("android")
    if not android:
        sys.exit("android_sdk: no `android` on PATH; run `mise install`")
    # Without --no-metrics, Google collects the commands and flags used.
    subprocess.run([android, "--no-metrics", f"--sdk={sdk}", "sdk", "install", *wanted], check=True)
    if still := missing(sdk, wanted):
        sys.exit(f"android_sdk: not installed: {', '.join(still)}")


if __name__ == "__main__":
    main()
