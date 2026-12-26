#!/usr/bin/env python3
"""The sources of the time zone file that are newest now (SPEC-0155), for the publishing workflow.

    python3 tools/timezone_releases.py --latest-map 2026f --out sources

Downloads the newest `tzdata` wheel of PyPI, checked against the hash PyPI gives, and the zone map
of the named release of timezone-boundary-builder, and prints `name=value` lines for the workflow:
`rules`, the IANA release, and `map`, the map's.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import re
import urllib.request
import zipfile

PYPI = "https://pypi.org/pypi/tzdata/json"
MAP = (
    "https://github.com/evansiroky/timezone-boundary-builder/releases/download/"
    "{release}/timezones-with-oceans.geojson.zip"
)


def wheel_of(document: dict) -> tuple[str, str]:
    """The address and SHA-256 of the wheel of the newest version of PyPI's JSON."""
    (wheel,) = [u for u in document["urls"] if u["filename"].endswith(".whl")]
    return wheel["url"], wheel["digests"]["sha256"]


def checked(data: bytes, sha256: str) -> bytes:
    if hashlib.sha256(data).hexdigest() != sha256:
        raise SystemExit("the download does not have the hash that was published")
    return data


def fetch(address: str) -> bytes:
    with urllib.request.urlopen(address, timeout=300) as response:
        return response.read()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--latest-map", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"\d{4}[a-z]+", args.latest_map):
        raise SystemExit(f"not a release of the map: {args.latest_map}")
    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    address, sha256 = wheel_of(json.loads(fetch(PYPI)))
    wheel = out / "tzdata.whl"
    wheel.write_bytes(checked(fetch(address), sha256))
    with zipfile.ZipFile(wheel) as archive:
        init = archive.read("tzdata/__init__.py").decode("utf-8")
    rules = re.search(r'^IANA_VERSION = "(\w+)"', init, re.MULTILINE).group(1)
    (out / "map.zip").write_bytes(fetch(MAP.format(release=args.latest_map)))
    print(f"rules={rules}")
    print(f"map={args.latest_map}")


if __name__ == "__main__":
    main()
