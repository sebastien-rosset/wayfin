#!/usr/bin/env python3
"""Which S-57 object classes and attributes the engine supports.

The list of what exists comes from GDAL's S-57 tables (`third-party-data/gdal-s57/`), not from the
project's specs, so a class that no spec mentions still shows. The counts come from the reference
cells in `third-party-data/noaa/`. What the engine does with a class is in `tools/s57-support.txt`,
one line for each stage: `read DEPARE DRGARE`. The stages are `read` (a known class in the chart
model), `drawn` (it has portrayal) and `checked` (the route check or the router uses it). The pull
request that adds support adds the line.

    python3 tools/s57-status.py                # every class, with its stages
    python3 tools/s57-status.py --attributes   # every attribute, with its count
    python3 tools/s57-status.py --check        # the support file names only what exists
"""

import collections
import csv
import pathlib
import struct
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import s57  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
CATALOGUE = "third-party-data/gdal-s57/gdal-3.13.4"
SUPPORT = "tools/s57-support.txt"
STAGES = ("read", "drawn", "checked")
# The codes of S-57 edition 3.1, Appendix A. GDAL's tables hold more (later additions, inland ENC,
# military layers).
S57_CLASSES = {*range(1, 161), *range(300, 313), *range(400, 403), *range(500, 505)}
S57_ATTRIBUTES = {*range(1, 30), *range(31, 189), *range(300, 305), *range(400, 403)}


def catalogue(root: pathlib.Path = ROOT) -> tuple:
    """(classes, attributes), each code -> (acronym, name)."""
    tables = []
    for file, name in (("s57objectclasses.csv", "ObjectClass"), ("s57attributes.csv", "Attribute")):
        with open(root / CATALOGUE / file, encoding="latin-1", newline="") as rows:
            tables.append({
                int(row["Code"]): (row["Acronym"].split()[0], row[name])
                for row in csv.DictReader(rows)
                if row["Code"].isdigit() and row["Acronym"]
            })
    return tuple(tables)


def chart_counts(root: pathlib.Path = ROOT) -> tuple:
    """(features per class code, uses per attribute code) in the reference cells."""
    classes, attributes = collections.Counter(), collections.Counter()
    for cell in sorted((root / "third-party-data" / "noaa").rglob("*.000")):
        for kind, fields in s57.records(cell.read_bytes()):
            if kind == "D" and "FRID" in fields:
                classes[struct.unpack("<H", fields["FRID"][0][7:9])[0]] += 1
                attributes.update(s57._attributes(fields).keys())
    return classes, attributes


def read_support(path: pathlib.Path, known: set) -> tuple:
    """(acronym -> stages, errors)."""
    stages, errors = collections.defaultdict(set), []
    for line in path.read_text(encoding="utf-8").splitlines() if path.exists() else []:
        if not line.strip() or line.startswith("#"):
            continue
        stage, *acronyms = line.split()
        if stage not in STAGES:
            errors.append(f"{path.name}: no stage '{stage}', only {', '.join(STAGES)}")
            continue
        for acronym in acronyms:
            if acronym in known:
                stages[acronym].add(stage)
            else:
                errors.append(f"{path.name}: the catalogue has no class '{acronym}'")
    return dict(stages), errors


def groups(table: dict, standard: set) -> tuple:
    return (
        ("S-57 edition 3.1", [c for c in table if c in standard]),
        ("Additions and extensions", [c for c in table if c not in standard]),
    )


def main(args: list, root: pathlib.Path = ROOT) -> int:
    classes, attributes = catalogue(root)
    stages, errors = read_support(root / SUPPORT, {acronym for acronym, _ in classes.values()})
    if args == ["--check"]:
        for error in errors:
            print(error)
        return 1 if errors else 0
    if args not in ([], ["--attributes"]):
        print(__doc__)
        return 2
    used, used_attributes = chart_counts(root)
    if args:
        print(" code acronym  in charts  name")
        for code, (acronym, name) in sorted(attributes.items()):
            print(f"{code:5} {acronym:8} {used_attributes[code]:9}  {name}")
        for title, group in groups(attributes, S57_ATTRIBUTES):
            seen = sum(c in used_attributes for c in group)
            print(f"\n{title}: {len(group)} attributes, {seen} in the reference cells.")
        return 0
    print(f" code acronym  in charts  {' '.join(f'{s:7}' for s in STAGES)}  name")
    for code, (acronym, name) in sorted(classes.items()):
        has = " ".join(f"{'yes' if s in stages.get(acronym, ()) else '-':7}" for s in STAGES)
        print(f"{code:5} {acronym:8} {used[code]:9}  {has}  {name}")
    for title, group in groups(classes, S57_CLASSES):
        seen = [c for c in group if used[c]]
        done = ", ".join(
            f"{sum(s in stages.get(classes[c][0], ()) for c in group)} {s}" for s in STAGES
        )
        print(f"\n{title}: {len(group)} classes, {len(seen)} in the reference cells; {done}.")
    for error in errors:
        print(error)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
