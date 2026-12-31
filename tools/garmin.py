#!/usr/bin/env python3
"""Builds, runs and tests the Garmin watch app in garmin/ with the Connect IQ SDK (ADR-0043).

The SDK is found from CONNECTIQ_SDK, or from the SDK the SDK Manager has as current. The signing
key is CONNECTIQ_KEY, or ~/.Garmin/developer_key.der.
"""

import argparse
import os
import pathlib
import subprocess
import sys
import time
import xml.etree.ElementTree

APP = pathlib.Path(__file__).resolve().parent.parent / "garmin"
DEVICE = "fenix847mm"
# How often the simulator is tried, two seconds apart, while a simulator just started gets ready.
TRIES = 15
MANAGER = {
    "darwin": "Library/Application Support/Garmin/ConnectIQ",
    "win32": "AppData/Roaming/Garmin/ConnectIQ",
    "linux": ".Garmin/ConnectIQ",
}


class Problem(Exception):
    """Something the developer has to set up or fix."""


def find_sdk(env, home: pathlib.Path, platform: str) -> pathlib.Path:
    """The SDK's directory."""
    named = env.get("CONNECTIQ_SDK")
    if not named:
        # The download tool of `sdk:garmin` uses the Linux directory on a Mac too.
        folders = [MANAGER["linux"], MANAGER.get(platform, MANAGER["linux"])]
        choices = [home / folder / "current-sdk.cfg" for folder in dict.fromkeys(folders)]
        current = next((c for c in choices if c.is_file()), None)
        if current is None:
            raise Problem("no Connect IQ SDK: run `mise run sdk:garmin` or set CONNECTIQ_SDK")
        named = current.read_text(encoding="utf-8").strip()
    sdk = pathlib.Path(named)
    if not (sdk / "bin").is_dir():
        raise Problem(f"{sdk} is not a Connect IQ SDK: it has no bin directory")
    return sdk


def link_devices(home: pathlib.Path, platform: str) -> None:
    """Shows a Mac's compiler the devices and fonts `sdk:garmin` downloaded.

    The download tool keeps them under ~/.Garmin, and the SDK looks under ~/Library. What is already
    there, such as the files of Garmin's own SDK Manager, is left alone, except an empty directory:
    the simulator makes one when it finds nothing.
    """
    if platform != "darwin":
        return
    for folder in ("Devices", "Fonts"):
        downloaded = home / MANAGER["linux"] / folder
        wanted = home / MANAGER["darwin"] / folder
        if not downloaded.is_dir() or wanted.is_symlink():
            continue
        if wanted.is_dir() and not any(wanted.iterdir()):
            wanted.rmdir()
        if not wanted.exists():
            wanted.parent.mkdir(parents=True, exist_ok=True)
            wanted.symlink_to(downloaded, target_is_directory=True)


def find_key(env, home: pathlib.Path) -> pathlib.Path:
    key = pathlib.Path(env.get("CONNECTIQ_KEY") or home / ".Garmin" / "developer_key.der")
    if not key.is_file():
        raise Problem(f"no signing key at {key}: see garmin/README.md")
    return key


def products(manifest: pathlib.Path) -> list[str]:
    """The devices the app is for."""
    tree = xml.etree.ElementTree.parse(manifest)
    return [e.attrib["id"] for e in tree.iter("{http://www.garmin.com/xml/connectiq}product")]


def tool(sdk: pathlib.Path, name: str, platform: str) -> str:
    return str(sdk / "bin" / (name + ".bat" if platform == "win32" else name))


def commit(app: pathlib.Path) -> str:
    """The commit of the sources, with a plus when there are changes on top of it."""
    try:
        run = lambda *args: subprocess.run(  # noqa: E731
            ["git", "-C", str(app), *args], capture_output=True, text=True, check=True
        ).stdout.strip()
        return run("rev-parse", "--short", "HEAD") + ("+" if run("status", "--porcelain", "--", ".") else "")
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def simulated(kind: str) -> bool:
    """Whether what is compiled is for the simulator."""
    return kind in ("run", "test")


def build_stamp(revision: str, now: time.struct_time, in_simulator: bool) -> str:
    """The source file that tells the app which build it is (SPEC-0232)."""
    when = time.strftime("%m-%d %H:%M", now)
    return f'// Written by tools/garmin.py at each build.\nconst BUILD = "{revision} {when}";\nconst SIMULATED = {str(in_simulator).lower()};\n'


def write_stamp(app: pathlib.Path, revision: str, in_simulator: bool) -> None:
    folder = app / "source" / "generated"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "Build.mc").write_text(build_stamp(revision, time.localtime(), in_simulator), encoding="utf-8")


def compile_command(sdk, key, kind: str, device: str, platform: str) -> list[str]:
    """monkeyc for one of: build or run (for a device), test, package (for the store)."""
    name = {"build": f"{device}.prg", "run": f"{device}.prg", "test": f"{device}-test.prg", "package": "app.iq"}[kind]
    command = [
        tool(sdk, "monkeyc", platform),
        "-f", str(APP / "monkey.jungle"),
        "-o", str(APP / "bin" / name),
        "-y", str(key),
        "-w",
        "-l", "2",
    ]
    if kind == "package":
        return command + ["-e", "-r"]
    command += ["-d", device]
    return command + (["-t"] if kind == "test" else [])


def passed(output: str) -> bool:
    """Whether monkeydo's test report is a pass. Anything unclear is not."""
    lines = [line.strip() for line in output.splitlines()]
    return any(line.startswith("PASSED") for line in lines) and not any(
        line.startswith("FAILED") for line in lines
    )


def simulate(sdk, program: str, device: str, platform, execute, start, wait) -> None:
    """Runs the unit tests, starting the simulator when none answers.

    `monkeydo` gives a report only when it reaches a simulator, so a run with a report is final.
    """
    command = [tool(sdk, "monkeydo", platform), program, device, "-t"]
    for attempt in range(TRIES):
        done = execute(command, capture_output=True, text=True)
        reported = any(line.strip().startswith(("PASSED", "FAILED")) for line in done.stdout.splitlines())
        if reported:
            break
        if attempt == 0:
            start([tool(sdk, "connectiq", platform)])
        wait(2)
    print(done.stdout, done.stderr, sep="")
    # monkeydo's exit status says nothing about the tests: it is not zero on a Mac when all pass.
    if not passed(done.stdout):
        raise Problem("the tests did not pass")


def show(sdk, program: str, device: str, platform, execute, start, wait) -> None:
    """Loads the app into the simulator, starting it when none answers.

    `monkeydo` stays attached while the app runs, so this returns when the app or simulator closes.
    """
    command = [tool(sdk, "monkeydo", platform), program, device]
    for attempt in range(TRIES):
        done = execute(command, capture_output=True, text=True)
        if "Unable to connect" not in done.stdout + done.stderr:
            print(done.stdout, done.stderr, sep="")
            return
        if attempt == 0:
            start([tool(sdk, "connectiq", platform)])
        wait(2)
    raise Problem("the simulator did not answer")


def run(kind: str, device: str, env, home, platform, execute=subprocess.run, start=subprocess.Popen, wait=time.sleep) -> None:
    sdk = find_sdk(env, home, platform)
    link_devices(home, platform)
    key = find_key(env, home)
    known = products(APP / "manifest.xml")
    if kind != "package" and device not in known:
        raise Problem(f"{device} is not in the manifest: {', '.join(known)}")
    (APP / "bin").mkdir(exist_ok=True)
    write_stamp(APP, commit(APP), simulated(kind))
    if execute(compile_command(sdk, key, kind, device, platform)).returncode != 0:
        raise Problem("the compiler failed")
    if kind == "test":
        program = str(APP / "bin" / f"{device}-test.prg")
        simulate(sdk, program, device, platform, execute, start, wait)
    elif kind == "run":
        program = str(APP / "bin" / f"{device}.prg")
        show(sdk, program, device, platform, execute, start, wait)


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=["build", "run", "test", "package"])
    parser.add_argument("device", nargs="?", default=DEVICE, help=f"a product of the manifest ({DEVICE})")
    args = parser.parse_args(argv)
    try:
        run(args.kind, args.device, os.environ, pathlib.Path.home(), sys.platform)
    except KeyboardInterrupt:  # how a run in the simulator is ended
        return 0
    except Problem as problem:
        print(problem, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
