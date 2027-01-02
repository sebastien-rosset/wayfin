#!/usr/bin/env python3
"""Generates the PGN catalogue of `ingest::n2k::pgn` from the vendored canboat database (SPEC-0026).

    python3 tools/gen_pgn_tables.py            # write catalogue.rs and fields.rs in crates/ingest/src/n2k/pgn/
    python3 tools/gen_pgn_tables.py --check    # fail if either file is not what would be written

The database is `third-party-data/canboat/canboat-10.2.0/canboat.json` (ADR-0026, option 4). Canboat's J1939
database, `canboat-j1939-10.2.0/canboat-j1939.json`, adds the definitions of the numbers it lacks (ADR-0026
decision 6, SPEC-0176). The output is
the same for the same input: rows sorted by PGN and, within a number, in the database's order; no dates.
The eight "fallback" definitions describe a range of numbers, not a PGN: they are not rows, but the
script checks that each is there and has the type the hand-written ranges of `pgn.rs` assume, so a new
release that changes them is looked at and not guessed at.

The project's supplement, `data/nmea2000/supplement.json`, is merged in first (ADR-0026 decision 5, SPEC-0057):
definitions canboat lacks, corrections to its fields and, in J1939 definitions, fields in bits canboat leaves
reserved, each with its source.

`fields.rs` (SPEC-0027) holds the fields of the definitions whose layout is fixed, and the names of
their lookups (SPEC-0083). The others are
left out, and listed with the reason in a comment at the top of that file.
"""

import copy
import datetime
import hashlib
import json
import math
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SOURCE = ROOT / "third-party-data" / "canboat" / "canboat-10.2.0" / "canboat.json"
OUTPUT = ROOT / "crates" / "ingest" / "src" / "n2k" / "pgn" / "catalogue.rs"
FIELDS_OUTPUT = OUTPUT.with_name("fields.rs")
SUPPLEMENT = ROOT / "data" / "nmea2000" / "supplement.json"
SUPPLEMENT_NAME = SUPPLEMENT.relative_to(ROOT).as_posix()
J1939_SOURCE = ROOT / "third-party-data" / "canboat" / "canboat-j1939-10.2.0" / "canboat-j1939.json"
# Where `take_j1939` marks a definition as J1939's, and where `load` notes the file for the headers.
J1939_MARK = "_j1939"
J1939_FILE = "_j1939_file"
# The database's table of names a lookup field refers to, by the key that names it.
NAME_SECTIONS = {
    "LookupEnumeration": "LookupEnumerations",
    "LookupBitEnumeration": "LookupBitEnumerations",
    "LookupIndirectEnumeration": "LookupIndirectEnumerations",
}

# The keys of a supplement's entries (SPEC-0057). Anything else is refused: a misspelt key would be ignored.
SOURCE_KEYS = {"kind", "reference", "date"}
SOURCE_KINDS = {"manual", "public-reference", "capture"}
REQUIRED_DEFINITION_KEYS = {"PGN", "Id", "Description", "Type", "Fields", "source"}
DEFINITION_KEYS = REQUIRED_DEFINITION_KEYS | {
    "Priority", "Length", "MinLength", "Complete",
    "RepeatingFieldSet1StartField", "RepeatingFieldSet1Size", "RepeatingFieldSet1CountField",
}
FIELD_KEYS = {
    "Id", "Name", "Description", "FieldType", "BitOffset", "BitLength", "Signed", "Resolution", "Offset", "Unit",
    "Match", "UnknownValue", "OutOfRangeValue", "ReservedValue", "RangeMin", "RangeMax", "LookupEnumeration",
}
CORRECTION_KEYS = {"pgn", "definition", "field", "key", "was", "now", "source"}
FILL_KEYS = {"pgn", "definition", "fields", "source"}
CORRECTABLE = {"Unit", "Resolution", "Offset", "Signed", "Name", "RangeMin", "RangeMax"}
# Where `merge` notes the source of a definition or a field, for the comment in the generated files.
MARK = "_supplement"

# The database's type of a definition, and the variant of `Transmission` it becomes.
TRANSMISSION = {"Single": "Single", "Fast": "Fast", "ISO": "Iso"}

# The fallback definition of each range, by its first number, and its type. `pgn.rs` has the ranges:
# 59392 to 65535 single; 126208 to 126975 and 130816 to 131071 fast; 126976 to 130815 per number.
FALLBACKS = {
    59392: "Single",
    61184: "Single",
    61440: "Single",
    65280: "Single",
    126208: "Fast",
    126720: "Fast",
    126976: "Mixed",
    130816: "Fast",
}

MAX_PGN = 0x3FFFF

# The database's type of a field, and the variant of `FieldKind` it becomes (SPEC-0027).
FIELD_KINDS = {
    "NUMBER": "Number",
    "LOOKUP": "Lookup",
    "INDIRECT_LOOKUP": "IndirectLookup",
    "BITLOOKUP": "BitLookup",
    "RESERVED": "Reserved",
    "SPARE": "Spare",
    "BINARY": "Binary",
    "STRING_FIX": "StringFix",
    "TIME": "Time",
    "DATE": "Date",
    "MMSI": "Mmsi",
    "DURATION": "Duration",
    "FLOAT": "Float",
    "PGN": "Pgn",
    "ADDRESS": "Address",
    "ISO_NAME": "IsoName",
    "DECIMAL": "Decimal",
    "STRING_LAU": "StringLau",
    "STRING_LZ": "StringLz",
    "DYNAMIC_FIELD_KEY": "DynamicKey",
    "DYNAMIC_FIELD_LENGTH": "DynamicLength",
    "DYNAMIC_FIELD_VALUE": "DynamicValue",
    "FIELD_INDEX": "FieldIndex",
    "VARIABLE": "Variable",
}

# Strings that start with their own length (SPEC-0042): a definition with one is read with a cursor.
STRING_TYPES = {"STRING_LAU", "STRING_LZ"}

# The types a key can give its value (SPEC-0091).
KEY_VALUE_TYPES = {"NUMBER", "DURATION", "LOOKUP", "BITLOOKUP", "ISO_NAME", "STRING_FIX"}

# The field that counts the bits of a binary field, as the database names it.
COUNT_OF_BITS = "numberOfBitsInBinaryDataField"

# Binary fields whose count the database gives no unit for and that is known to count bytes: canboat 10
# describes "Count / 4 presets stored", and its recording of one preset counts 4 (SPEC-0091, #332).
COUNTS_OF_BYTES = {(130820, "fusionSiriusxmPresets")}

# Types that only mean something beside the PGN whose field they name (SPEC-0093): a definition with one and
# no such PGN before it is left out.
UNREADABLE_FIELD_TYPES = {
    "FIELD_INDEX",
    "VARIABLE",
}

# A special value must fit in an `i64` (and its sign must not need the 64th bit).
SPECIAL_VALUES = (("UnknownValue", "unknown"), ("OutOfRangeValue", "out_of_range"), ("ReservedValue", "reserved"))


class GeneratorError(Exception):
    """The database is not what the generator was written for."""


def rust_string(text: str) -> str:
    """A Rust string literal in ASCII: quotes, backslashes, control characters and non-ASCII escaped."""
    out = []
    for char in text:
        if char == '"':
            out.append('\\"')
        elif char == "\\":
            out.append("\\\\")
        elif char == "\n":
            out.append("\\n")
        elif char == "\t":
            out.append("\\t")
        elif char == "\r":
            out.append("\\r")
        elif " " <= char <= "~":
            out.append(char)
        else:
            out.append(f"\\u{{{ord(char):x}}}")
    return '"' + "".join(out) + '"'


def option(value) -> str:
    return "None" if value is None else f"Some({value})"


def check_keys(what: str, value, required: set, allowed: set) -> None:
    if not isinstance(value, dict):
        raise GeneratorError(f"{what} is not an object")
    unknown, missing = sorted(set(value) - allowed), sorted(required - set(value))
    if unknown:
        raise GeneratorError(f"{what}: unknown key {unknown[0]!r}")
    if missing:
        raise GeneratorError(f"{what}: the key {missing[0]!r} is missing")


def source_note(what: str, source) -> str:
    """The comment that gives an entry's source."""
    ok = (
        isinstance(source, dict)
        and set(source) == SOURCE_KEYS
        and all(isinstance(v, str) and v.strip() and v.isprintable() for v in source.values())
        and source["kind"] in SOURCE_KINDS
    )
    if ok:
        try:
            datetime.date.fromisoformat(source["date"])
        except ValueError:
            ok = False
    if not ok:
        raise GeneratorError(f"{what}: the source needs a kind ({', '.join(sorted(SOURCE_KINDS))}), a reference and a date")
    return f"// supplement: {source['kind']}, {source['reference']} ({source['date']})"


# SI units the database uses nowhere that a supplement may give (SPEC-0057). `pgn::to_si` knows each.
ADDED_UNITS = {"m/s2", "km/L"}


def check_unit(what: str, unit, units: set) -> None:
    if unit is not None and unit not in units and unit not in ADDED_UNITS:
        raise GeneratorError(f"{what}: the database uses the unit {unit!r} nowhere, so it would not be converted")


def matches(entry: dict) -> dict:
    """The match values of a definition, by bit position."""
    return {(f.get("BitOffset"), f.get("BitLength")): f["Match"] for f in entry.get("Fields") or [] if "Match" in f}


def check_addition(entry: dict, existing: list) -> None:
    where = f"PGN {entry['PGN']} {entry['Id']}"
    ours = matches(entry)
    for other in existing:
        if other["PGN"] != entry["PGN"]:
            continue
        if other.get("Id") == entry["Id"]:
            raise GeneratorError(f"{where}: the id is already used by a definition of this PGN")
        theirs = matches(other)
        if not any(theirs[at] != ours[at] for at in ours.keys() & theirs.keys()):
            raise GeneratorError(f"{where}: it cannot be told apart from {other.get('Id')}: give it a different match value or make a correction")


def correct(database: dict, entry: dict, note: str, units: set, seen: set) -> None:
    pgn, ident, name, key = entry["pgn"], entry["definition"], entry["field"], entry["key"]
    where = f"correction of PGN {pgn} {ident} {name}"
    if key not in CORRECTABLE:
        raise GeneratorError(f"{where}: {key!r} cannot be corrected ({', '.join(sorted(CORRECTABLE))} can)")
    found = [e for e in database["PGNs"] if not e.get("Fallback") and e["PGN"] == pgn and e.get("Id") == ident]
    if len(found) != 1:
        raise GeneratorError(f"{where}: there is no definition with this PGN and id")
    fields = [f for f in found[0].get("Fields") or [] if f.get("Id") == name]
    if len(fields) != 1:
        raise GeneratorError(f"{where}: there is no field with this id")
    if (pgn, ident, name, key) in seen:
        raise GeneratorError(f"{where}: {key} is corrected twice")
    seen.add((pgn, ident, name, key))
    if left_out_reason(found[0]) is not None:
        raise GeneratorError(f"{where}: the definition is left out of the field tables, so this would change nothing")
    field, was, now = fields[0], entry["was"], entry["now"]
    current = field.get(key)
    if type(current) is bool or type(was) is bool:
        same = current is was
    else:
        same = current == was
    if not same:
        raise GeneratorError(f"{where}: {key} was expected to be {was!r} and is {current!r}: look at it again")
    if key == "Unit":
        check_unit(where, now, units)
    elif key == "Signed" and not isinstance(now, bool):
        raise GeneratorError(f"{where}: Signed is true or false")
    elif key == "Name" and not (isinstance(now, str) and now):
        raise GeneratorError(f"{where}: a name is a non-empty string")
    elif key in ("RangeMin", "RangeMax") and not (now is None or is_finite(now)):
        raise GeneratorError(f"{where}: {key} is a finite number")
    if now is None:
        field.pop(key, None)
    else:
        field[key] = now
    field.setdefault(MARK, []).append(note)


# J1939 fields whose raw numbers from 0xFB up are values: a gear (251 is one canboat's range takes) and an
# address, which names a device.
FULL_RANGE = ("transmissionSelectedGear", "transmissionCurrentGear", "sourceAddressOfControllingDevice")


def mark_no_value(field: dict) -> None:
    """J1939's codes for "no value" (SPEC-0176). In a measurement of a byte or more a top byte of 0xFF is
    not available, 0xFE an error and 0xFB to 0xFD are reserved. In a two-bit state, or a shorter measurement
    with a unit, all ones is not available and one less an error. The range ends below them."""
    bits = field.get("BitLength")
    if field.get("FieldType") not in ("NUMBER", "DURATION") or not isinstance(bits, int):
        return
    step, offset = field.get("Resolution", 1), field.get("Offset", 0)
    if bits >= 8:
        if field["Id"].startswith(FULL_RANGE):
            return
        shift = bits - 8
        field["UnknownValue"] = (1 << bits) - 1
        field["OutOfRangeValue"] = 0xFE << shift
        field["ReservedValue"] = 0xFB << shift
        highest = (0xFB << shift) - 1
    elif bits == 2 or (bits > 2 and field.get("Unit")):
        field["UnknownValue"] = (1 << bits) - 1
        field["OutOfRangeValue"] = (1 << bits) - 2
        highest = (1 << bits) - 3
    else:
        return
    highest = highest * step + offset
    field["RangeMax"] = min(field.get("RangeMax", highest), highest)


def add_names(database: dict, theirs: dict, entry: dict) -> None:
    """Adds the tables of names that a definition's lookups use."""
    for field in entry.get("Fields") or []:
        for key, section in NAME_SECTIONS.items():
            name = field.get(key)
            if name is None:
                continue
            found = [t for t in theirs.get(section, []) if t["Name"] == name]
            if len(found) != 1:
                raise GeneratorError(f"J1939 PGN {entry['PGN']}: there is no table {name!r}")
            ours = [t for t in database.get(section, []) if t["Name"] == name]
            if not ours:
                database.setdefault(section, []).append(copy.deepcopy(found[0]))
            elif ours[0] != found[0]:
                raise GeneratorError(f"the table {name!r} differs between the two databases")


def take_j1939(database: dict, j1939: dict) -> dict:
    """The database with every J1939 definition of a number it lacks (SPEC-0176). The arguments are not
    changed."""
    if j1939.get("Protocol") != "j1939":
        raise GeneratorError("the J1939 database does not say it is of the J1939 protocol")
    merged = copy.deepcopy(database)
    have = {e["PGN"] for e in database["PGNs"] if not e.get("Fallback")}
    for theirs in j1939["PGNs"]:
        # A fallback, or a catch-all for a range (its id starts with the range), is no definition.
        if theirs.get("Fallback") or theirs["PGN"] in have or theirs["Id"].startswith("0x"):
            continue
        entry = copy.deepcopy(theirs)
        entry[J1939_MARK] = True
        for field in entry.get("Fields") or []:
            mark_no_value(field)
        # A list of any length is sent with the transport protocol when it does not fit in one frame.
        if entry.get("RepeatingFieldSet1Size"):
            entry["Type"] = "ISO"
        add_names(merged, j1939, entry)
        merged["PGNs"].append(entry)
    return merged


def fill_reserved(entry: dict, added: dict, note: str) -> None:
    """Puts a field in bits that are reserved, and keeps the rest of them reserved."""
    where = f"PGN {entry['PGN']} {entry['Id']}: field {added.get('Id')}"
    start, bits = added.get("BitOffset"), added.get("BitLength")
    if not isinstance(start, int) or not isinstance(bits, int) or bits <= 0:
        raise GeneratorError(f"{where}: it needs a bit offset and a bit length")
    fields = entry["Fields"]
    for at, old in enumerate(fields):
        low, high = old.get("BitOffset", 0), old.get("BitOffset", 0) + old.get("BitLength", 0)
        if old["FieldType"] == "RESERVED" and low <= start and start + bits <= high:
            break
    else:
        raise GeneratorError(f"{where}: its bits are not all reserved")
    if any(f.get("Id") == added["Id"] for f in fields):
        raise GeneratorError(f"{where}: the id is already used")
    new = copy.deepcopy(added)
    new[MARK] = [note]
    mark_no_value(new)
    gap = lambda a, b: {**old, "BitOffset": a, "BitLength": b - a}
    pieces = ([gap(low, start)] if low < start else []) + [new] + ([gap(start + bits, high)] if start + bits < high else [])
    fields[at : at + 1] = pieces
    for number, spare in enumerate(f for f in fields if f["FieldType"] == "RESERVED"):
        spare["Id"] = "reserved" if number == 0 else f"reserved{number + 1}"


def merge(database: dict, supplement: dict) -> dict:
    """The database with the supplement's corrections and definitions (SPEC-0057). The argument is not changed."""
    check_keys("the supplement", supplement, {"definitions", "corrections"}, {"definitions", "corrections", "fields"})
    merged = copy.deepcopy(database)
    units = {f["Unit"] for e in database["PGNs"] for f in e.get("Fields") or [] if "Unit" in f}
    seen = set()
    for index, entry in enumerate(supplement["corrections"]):
        what = f"correction {index + 1}"
        check_keys(what, entry, CORRECTION_KEYS - {"source"}, CORRECTION_KEYS)
        correct(merged, entry, source_note(what, entry.get("source")), units, seen)
    for index, added in enumerate(supplement["definitions"]):
        what = f"definition {index + 1}"
        check_keys(what, added, REQUIRED_DEFINITION_KEYS - {"source"}, DEFINITION_KEYS)
        note = source_note(what, added.get("source"))
        entry = copy.deepcopy(added)
        del entry["source"]
        for field in entry["Fields"]:
            check_keys(f"{what}, a field", field, {"Id", "FieldType"}, FIELD_KEYS)
            check_unit(what, field.get("Unit"), units)
            table = field.get("LookupEnumeration")
            if table is not None and not any(t["Name"] == table for t in database.get("LookupEnumerations", [])):
                raise GeneratorError(f"{what}: the database has no table {table!r}")
        check_addition(entry, [e for e in merged["PGNs"] if not e.get("Fallback")])
        entry[MARK] = note
        merged["PGNs"].append(entry)
    for index, filled in enumerate(supplement.get("fields", [])):
        what = f"fields {index + 1}"
        check_keys(what, filled, FILL_KEYS - {"source"}, FILL_KEYS)
        note = source_note(what, filled.get("source"))
        found = [e for e in merged["PGNs"] if e.get(J1939_MARK) and (e["PGN"], e["Id"]) == (filled["pgn"], filled["definition"])]
        if not found:
            raise GeneratorError(f"{what}: there is no J1939 definition with this PGN and id")
        for field in filled["fields"]:
            check_keys(f"{what}, a field", field, {"Id", "FieldType"}, FIELD_KEYS)
            check_unit(what, field.get("Unit"), units)
            fill_reserved(found[0], field, note)
    return merged


def check_fallbacks(entries: list) -> None:
    found = {}
    for entry in entries:
        if entry.get("Fallback"):
            pgn = entry["PGN"]
            if pgn not in FALLBACKS:
                raise GeneratorError(f"fallback definition {pgn} is not one the generator knows")
            found[pgn] = entry["Type"]
    for pgn, kind in FALLBACKS.items():
        if pgn not in found:
            raise GeneratorError(f"the fallback definition for the range at {pgn} is missing")
        if found[pgn] != kind:
            raise GeneratorError(f"the fallback definition at {pgn} is {found[pgn]}, not {kind}: check pgn.rs")


def row(entry: dict) -> str:
    pgn, ident, description = entry["PGN"], entry.get("Id") or "", entry.get("Description") or ""
    if not isinstance(pgn, int) or not 0 <= pgn <= MAX_PGN:
        raise GeneratorError(f"PGN {pgn!r} does not fit in 18 bits")
    if not ident or not description:
        raise GeneratorError(f"PGN {pgn}: a definition needs an id and a description")
    kind = entry.get("Type")
    if kind not in TRANSMISSION:
        raise GeneratorError(f"PGN {pgn} {ident}: unknown type {kind!r}")
    return (
        f"    PgnInfo {{ pgn: {pgn}, id: {rust_string(ident)}, description: {rust_string(description)}, "
        f"transmission: {TRANSMISSION[kind]}, priority: {option(entry.get('Priority'))}, "
        f"length: {option(entry.get('Length'))}, min_length: {option(entry.get('MinLength'))}, "
        f"complete: {'true' if entry.get('Complete') else 'false'} }},"
    )


def header(database: dict, sha256: str, what: str, supplement_sha: str = None) -> list:
    lines = [
        "// GENERATED by tools/gen_pgn_tables.py. DO NOT EDIT: change the generator or the vendored",
        f"// database and run the generator again ({what}).",
        "//",
        f"// Source: the canboat database, version {database['Version']}, SHA-256 {sha256}.",
        f"// Licence of the source repository: {database['License']}. Its notice, kept as it asks:",
        "//",
    ]
    for line in database["Copyright"].strip("\n").split("\n"):
        lines.append(("// " + line).rstrip())
    if J1939_FILE in database:
        version, sha = database[J1939_FILE]
        lines += [
            "//",
            f"// With the J1939 definitions of canboat's J1939 database, version {version}, SHA-256 {sha},",
            "// under the same licence.",
        ]
    if supplement_sha:
        lines += [
            "//",
            f"// Merged with the project's supplement, {SUPPLEMENT_NAME}, SHA-256 {supplement_sha}.",
            "// Its entries are under the project's licence, and each is marked with its source.",
        ]
    return lines


def render(database: dict, sha256: str, supplement_sha: str = None) -> str:
    entries = database["PGNs"]
    check_fallbacks(entries)
    rows = [e for e in entries if not e.get("Fallback")]
    rows = sorted(rows, key=lambda e: e["PGN"])  # stable: the database's order within a number
    lines = header(database, sha256, "SPEC-0026", supplement_sha)
    lines += [
        "",
        "use super::PgnInfo;",
        "use super::Transmission::{Fast, Iso, Single};",
        "",
        "#[rustfmt::skip]",
        f"pub(super) static ENTRIES: [PgnInfo; {len(rows)}] = [",
    ]
    for e in rows:
        if MARK in e:
            lines.append("    " + e[MARK])
        lines.append(row(e))
    lines.append("];")
    return "\n".join(lines) + "\n"


def special(entry: dict, field: dict, key: str) -> str:
    value = field.get(key)
    if value is None:
        return "None"
    if isinstance(value, bool) or not isinstance(value, int) or not -(2**63) < value < 2**63:
        raise GeneratorError(f"PGN {entry['PGN']} {entry.get('Id')}: field {field.get('Id')}: {key} {value!r} does not fit in 63 bits")
    return f"Some({value})"


def is_finite(value) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def range_of(entry: dict, field: dict) -> str:
    """The limits the database states for a field, in its unit (SPEC-0140). One end may be open."""
    low, high = field.get("RangeMin"), field.get("RangeMax")
    if low is None and high is None:
        return "None"
    where = f"PGN {entry['PGN']} {entry.get('Id')}: field {field.get('Id')}"
    for value in (low, high):
        if value is not None and not is_finite(value):
            raise GeneratorError(f"{where}: range {value!r} is not a finite number")
    if low is not None and high is not None and low > high:
        raise GeneratorError(f"{where}: range {low!r} to {high!r} is empty")
    low_text = "f64::NEG_INFINITY" if low is None else float_literal(low)
    high_text = "f64::INFINITY" if high is None else float_literal(high)
    return f"Some(({low_text}, {high_text}))"


def float_literal(value) -> str:
    return repr(float(value))


def is_counted_binary(field: dict) -> bool:
    """A binary field whose length in bits is in the field just before it, which says that it counts bits
    (SPEC-0091). A count whose unit the database does not state is not one."""
    return (
        field.get("FieldType") == "BINARY"
        and bool(field.get("BitLengthVariable"))
        and field.get("BitLengthField") == field.get("Order", 0) - 1
    )


def check_counts(entry: dict) -> None:
    """The bytes the database says stand between a record's length and its value are those the fields add up
    to, which is what the decoder subtracts."""
    between = None
    overhead = 0
    for field in entry["Fields"]:
        if field["FieldType"] == "DYNAMIC_FIELD_LENGTH":
            between, overhead = 0, field.get("DynamicFieldLengthOverhead", 0)
        elif field["FieldType"] == "DYNAMIC_FIELD_VALUE":
            if between is not None and between != overhead * 8:
                raise GeneratorError(
                    f"PGN {entry['PGN']} {entry.get('Id')}: {between} bits stand between the length and the value, "
                    f"the database says {overhead} bytes"
                )
        elif between is not None:
            between += field.get("BitLength", 0)


def is_group(entry: dict) -> bool:
    """A group function (SPEC-0093): it names a PGN and then fields of that PGN and their values."""
    orders = {kind: [f.get("Order", 0) for f in entry.get("Fields") or [] if f.get("FieldType") == kind]
              for kind in ("PGN", "VARIABLE")}
    named = any(f.get("Id") == "pgn" for f in entry.get("Fields") or [] if f.get("FieldType") == "PGN")
    return named and bool(orders["VARIABLE"]) and min(orders["PGN"]) < min(orders["VARIABLE"])


def has_no_width(field: dict) -> bool:
    """Whether the length of a field is only known from the payload."""
    return field.get("FieldType") in STRING_TYPES | {"DYNAMIC_FIELD_VALUE", "VARIABLE"} or is_counted_binary(field)


def is_nested(entry: dict) -> bool:
    """Whether the second repeating set is inside the first (SPEC-0177)."""
    return bool(entry.get("RepeatingFieldSet2Size")) and entry.get("RepeatingFieldSet2Parent") == 1


def check_nested(entry: dict) -> None:
    """The reader walks an inner set that ends the outer one and is counted by a field of it before the
    inner set, all of fixed width (SPEC-0177)."""
    where = f"PGN {entry['PGN']} {entry.get('Id')}: the inner repeating set"
    first, size = entry.get("RepeatingFieldSet1StartField"), entry.get("RepeatingFieldSet1Size") or 0
    start, inner = entry.get("RepeatingFieldSet2StartField"), entry["RepeatingFieldSet2Size"]
    count = entry.get("RepeatingFieldSet2CountField")
    if entry.get("RepeatingFieldSet3Size"):
        raise GeneratorError(f"{where} has another set, a third level is not read")
    if entry.get("RepeatingFieldSet1CountField") is not None:
        raise GeneratorError(f"{where} is inside a counted set, which is not read")
    if first is None or start is None or start <= first or start + inner != first + size:
        raise GeneratorError(f"{where} is not the end of the outer one")
    if count is None or not first <= count < start:
        raise GeneratorError(f"{where} has no count in the outer set before it")
    if any(has_no_width(f) or f.get("Condition") for f in entry["Fields"]):
        raise GeneratorError(f"{where} is in a definition whose fields are not of fixed width")


def left_out_reason(entry: dict):
    """Why a definition cannot be read generically, or None when it can. Fails on a type never seen."""
    fields = entry.get("Fields") or []
    if not fields:
        return "no fields"
    reasons = []
    group = is_group(entry)
    for field in fields:
        kind = field.get("FieldType")
        if kind not in FIELD_KINDS and kind not in UNREADABLE_FIELD_TYPES:
            raise GeneratorError(f"PGN {entry['PGN']} {entry.get('Id')}: field {field.get('Id')} has the unknown type {kind!r}")
        if kind in UNREADABLE_FIELD_TYPES and not group:
            reasons.append(kind)
        # A string starts with its length (SPEC-0042); a counted binary field and a value of a key
        # have it in another field (SPEC-0091).
        if (is_counted_binary(field) and entry["Fields"][field["Order"] - 2].get("Id") != COUNT_OF_BITS
                and (entry["PGN"], entry.get("Id")) not in COUNTS_OF_BYTES):
            reasons.append("length in a unit that is not stated")
        if not has_no_width(field):
            if "BitLength" not in field:
                reasons.append("no bit length")
            if field.get("BitLengthVariable"):
                reasons.append("variable length")
        condition = field.get("Condition")
        if condition and not (group and condition == "PGNIsProprietary"):
            reasons.append("condition")
    first = entry.get("RepeatingFieldSet1StartField")
    size = entry.get("RepeatingFieldSet1Size")
    if group:
        pass  # The sets are pairs that the decoder walks by their counts.
    elif entry.get("RepeatingFieldSet2Size") and entry.get("RepeatingFieldSet2Parent") != 1:
        reasons.append("second repeating set")
    elif size:
        count = entry.get("RepeatingFieldSet1CountField")
        last = first is not None and first - 1 + size == len(fields)
        # Fields after the set are found only by walking the payload, repetition by counted repetition.
        followed = (
            first is not None
            and first - 1 + size < len(fields)
            and count is not None
            and any(has_no_width(f) for f in fields)
        )
        if not (last or followed) or (count is not None and count >= first):
            reasons.append("repeating set that is not last")
    if not reasons:
        return None
    return ", ".join(sorted(set(reasons)))


class NameTables:
    """The tables of names of the lookup fields (SPEC-0083): one static per enumeration that is used."""

    def __init__(self, database: dict):
        self.sources = {
            "Values": ("LookupEnumerations", "EnumValues", "(u64, &str)", lambda v: v["Value"]),
            "Bits": ("LookupBitEnumerations", "EnumBitValues", "(u8, &str)", lambda v: v["Bit"]),
            "Indirect": ("LookupIndirectEnumerations", "EnumValues", "((u64, u64), &str)", lambda v: (v["Value1"], v["Value2"])),
        }
        self.enumerations = {
            variant: {e["Name"]: e[values] for e in database.get(section, [])}
            for variant, (section, values, _, _) in self.sources.items()
        }
        self.types = {e["Name"]: e["EnumFieldTypeValues"] for e in database.get("LookupFieldTypeEnumerations", [])}
        self.statics = {}
        self.tables = []
        self.kinds = set()

    def static(self, where: str, variant: str, name: str) -> str:
        if (variant, name) not in self.statics:
            values = self.enumerations[variant].get(name)
            if values is None:
                raise GeneratorError(f"{where}: the database has no {self.sources[variant][0]} table {name!r}")
            _, _, kind, key = self.sources[variant]
            rows = sorted(values, key=key)
            keys = [key(v) for v in rows]
            if len(set(keys)) != len(keys):
                raise GeneratorError(f"{where}: the table {name!r} names a number twice")
            ident = f"N{len(self.tables)}"

            def literal(value) -> str:
                number = key(value)
                number = f"({number[0]}, {number[1]})" if isinstance(number, tuple) else str(number)
                return f"({number}, {rust_string(value['Name'])})"

            self.tables.append(
                f"#[rustfmt::skip]\nstatic {ident}: [{kind}; {len(rows)}] = [{', '.join(map(literal, rows))}];\n"
            )
            self.statics[(variant, name)] = ident
        return self.statics[(variant, name)]

    def keys(self, where: str, name: str) -> str:
        """The table of a key: for each number, the description of the value it announces."""
        if ("Keys", name) not in self.statics:
            values = self.types.get(name)
            if values is None:
                raise GeneratorError(f"{where}: the database has no LookupFieldTypeEnumerations table {name!r}")
            rows = sorted(values, key=lambda v: v["value"])
            if len({v["value"] for v in rows}) != len(rows):
                raise GeneratorError(f"{where}: the table {name!r} names a number twice")
            lines = []
            for value in rows:
                kind = value.get("FieldType")
                if kind not in KEY_VALUE_TYPES:
                    raise GeneratorError(f"{where}: {value.get('name')!r} has the unknown type {kind!r}")
                names = "Names::Unnamed"
                if kind == "LOOKUP":
                    names = f"Names::Values(&{self.static(where, 'Values', value['LookupEnumeration'])})"
                elif kind == "BITLOOKUP":
                    names = f"Names::Bits(&{self.static(where, 'Bits', value['LookupBitEnumeration'])})"
                self.kinds.add(FIELD_KINDS[kind])
                lines.append(
                    f"    ({value['value']}, FieldInfo {{ id: \"value\", name: {rust_string(value['name'])}, "
                    f"kind: {FIELD_KINDS[kind]}, bit_offset: 0, bit_length: {int(value['Bits'])}, "
                    f"signed: {'true' if value.get('Signed') else 'false'}, "
                    f"resolution: {float_literal(value.get('Resolution', 1.0))}, offset: 0.0, "
                    f"unit: {rust_string(value.get('Unit') or '')}, match_value: None, unknown: None, "
                    f"out_of_range: None, reserved: None, range: None, names: {names} }}),"
                )
            ident = f"K{len(self.tables)}"
            self.tables.append(
                f"#[rustfmt::skip]\nstatic {ident}: [(u64, FieldInfo); {len(rows)}] = [\n" + "\n".join(lines) + "\n];\n"
            )
            self.statics[("Keys", name)] = ident
        return self.statics[("Keys", name)]

    def of(self, entry: dict, field: dict) -> str:
        """The `Names` of a field."""
        where = f"PGN {entry['PGN']} {entry.get('Id')}: field {field.get('Id')}"
        kind = field["FieldType"]
        if kind == "DYNAMIC_FIELD_KEY":
            return f"Names::Keys(&{self.keys(where, field.get('LookupFieldTypeEnumeration'))})"
        if kind == "LOOKUP" and "LookupEnumeration" in field:
            return f"Names::Values(&{self.static(where, 'Values', field['LookupEnumeration'])})"
        if kind == "BITLOOKUP" and "LookupBitEnumeration" in field:
            return f"Names::Bits(&{self.static(where, 'Bits', field['LookupBitEnumeration'])})"
        if kind == "INDIRECT_LOOKUP" and "LookupIndirectEnumeration" in field:
            by = field.get("LookupIndirectEnumerationFieldOrder")
            if not isinstance(by, int) or not 1 <= by <= len(entry["Fields"]) or entry["Fields"][by - 1] is field:
                raise GeneratorError(f"{where}: {by!r} is not the order of another field")
            table = self.static(where, "Indirect", field["LookupIndirectEnumeration"])
            return f"Names::Indirect {{ by: {by}, names: &{table} }}"
        return "Names::Unnamed"


def is_signed(field: dict, bits: int) -> bool:
    """Whether the raw number is two's complement. The database also marks "signed" the fields that are an
    unsigned number less an offset: their "not available" value does not fit a signed number of their width
    (SPEC-0127 Decision 1)."""
    unknown = field.get("UnknownValue")
    return bool(field.get("Signed")) and not (isinstance(unknown, int) and unknown >= 1 << max(bits - 1, 0))


def field_row(entry: dict, field: dict, names: str, expected_offset: int, after_string: bool = False) -> tuple:
    """The row of a field. `expected_offset` is where it starts when the layout is still fixed; after the
    first string it is not known, the row says 0, and the database's offset is not checked (SPEC-0042)."""
    where = f"PGN {entry['PGN']} {entry.get('Id')}: field {field.get('Id')}"
    kind = field["FieldType"]
    if has_no_width(field):
        bits = 0
    else:
        bits = field["BitLength"]
        if not isinstance(bits, int) or bits <= 0:
            raise GeneratorError(f"{where}: bit length {bits!r}")
    if not after_string and field.get("BitOffset") != expected_offset:
        raise GeneratorError(f"{where}: starts at bit {field.get('BitOffset')!r}, expected {expected_offset}")
    if after_string:
        expected_offset = 0
    resolution = field.get("Resolution", 1.0)
    # For a counted binary field: how many bits each of its count is.
    if is_counted_binary(field) and (entry["PGN"], entry.get("Id")) in COUNTS_OF_BYTES:
        resolution = 8.0
    if not isinstance(resolution, (int, float)) or isinstance(resolution, bool) or not (math.isfinite(resolution) and resolution > 0):
        raise GeneratorError(f"{where}: resolution {resolution!r} is not a finite positive number")
    match = field.get("Match")
    if match is not None and (isinstance(match, bool) or not isinstance(match, int)):
        raise GeneratorError(f"{where}: match {match!r} is not an integer")
    offset = field.get("Offset", 0.0)
    if not isinstance(offset, (int, float)) or isinstance(offset, bool) or not math.isfinite(offset):
        raise GeneratorError(f"{where}: offset {offset!r} is not a finite number")
    text = (
        f"    FieldInfo {{ id: {rust_string(field.get('Id') or '')}, name: {rust_string(field.get('Name') or '')}, "
        f"kind: {FIELD_KINDS[kind]}, bit_offset: {expected_offset}, bit_length: {bits}, "
        f"signed: {'true' if is_signed(field, bits) else 'false'}, resolution: {float_literal(resolution)}, "
        f"offset: {float_literal(offset)}, unit: {rust_string(field.get('Unit') or '')}, "
        f"match_value: {option(match)}, "
        + ", ".join(f"{name}: {special(entry, field, key)}" for key, name in SPECIAL_VALUES)
        + f", range: {range_of(entry, field)}, names: {names} }},"
    )
    return text, FIELD_KINDS[kind], bits


def render_fields(database: dict, sha256: str, supplement_sha: str = None) -> str:
    entries = database["PGNs"]
    check_fallbacks(entries)
    rows = sorted((e for e in entries if not e.get("Fallback")), key=lambda e: e["PGN"])
    left_out, included = [], []
    for entry in rows:
        reason = left_out_reason(entry)
        if reason is None:
            included.append(entry)
        else:
            left_out.append(f"//   {entry['PGN']} {entry.get('Id')}: {reason}")
    kinds, tables, definitions = set(), [], []
    names = NameTables(database)
    for index, entry in enumerate(included):
        check_counts(entry)
        lines, position, after_string, described = [], 0, False, False
        for field in entry["Fields"]:
            # Without a key the value is bytes, and then something has to say how many.
            described = described or field["FieldType"] in ("DYNAMIC_FIELD_KEY", "DYNAMIC_FIELD_LENGTH")
            if field["FieldType"] == "DYNAMIC_FIELD_VALUE" and (not described or field.get("Id") != "value"):
                raise GeneratorError(
                    f"PGN {entry['PGN']} {entry.get('Id')}: a value field needs a key or a length before it and the id 'value'"
                )
            text, kind, bits = field_row(entry, field, names.of(entry, field), position, after_string)
            kinds.add(kind)
            lines += ["    " + note for note in field.get(MARK, [])]
            lines.append(text)
            position += bits
            # After a field that is only there sometimes, the payload says where the next one starts.
            if has_no_width(field) or field.get("Condition"):
                after_string = True
        length = entry.get("Length")
        if length is not None and position > length * 8:
            raise GeneratorError(
                f"PGN {entry['PGN']} {entry.get('Id')}: the fields end at bit {position}, past its length of {length} bytes"
            )
        note = f"{entry[MARK]}\n" if MARK in entry else ""
        tables.append(
            f"{note}#[rustfmt::skip]\nstatic F{index}: [FieldInfo; {len(entry['Fields'])}] = [\n" + "\n".join(lines) + "\n];\n"
        )
        size = entry.get("RepeatingFieldSet1Size")
        if size and not is_group(entry):
            count = entry.get("RepeatingFieldSet1CountField")
            inner = "None"
            if is_nested(entry):
                check_nested(entry)
                inner = (
                    f"Some(&Repeat {{ start_field: {entry['RepeatingFieldSet2StartField']}, "
                    f"size: {entry['RepeatingFieldSet2Size']}, "
                    f"count_field: {option(entry['RepeatingFieldSet2CountField'])}, inner: None }})"
                )
            repeat = (
                f"Some(Repeat {{ start_field: {entry['RepeatingFieldSet1StartField']}, size: {size}, "
                f"count_field: {option(count)}, inner: {inner} }})"
            )
        else:
            repeat = "None"
        definitions.append(
            f"    Definition {{ pgn: {entry['PGN']}, id: {rust_string(entry['Id'])}, fields: &F{index}, repeat: {repeat} }},"
        )
    lines = header(database, sha256, "SPEC-0027", supplement_sha)
    lines += ["//", f"// Left out because their layout is not fixed or not readable yet (SPEC-0027): {len(left_out)} definitions."]
    lines += left_out
    lines.append("")
    lines.append("#[rustfmt::skip]")
    kinds |= names.kinds
    if kinds:
        lines.append("use super::FieldKind::{" + ", ".join(sorted(kinds)) + "};")
    lines += ["use super::{Definition, FieldInfo, Names, Repeat};", ""]
    j1939 = sorted({e["PGN"] for e in rows if e.get(J1939_MARK)})
    if j1939:
        lines += [
            "/// The numbers whose definition is J1939's, in order.",
            "#[rustfmt::skip]",
            f"pub(super) static J1939: [u32; {len(j1939)}] = [{', '.join(map(str, j1939))}];",
            "",
        ]
    text = "\n".join(lines) + "\n" + "\n".join(names.tables + tables)
    text += f"\n#[rustfmt::skip]\npub(super) static DEFINITIONS: [Definition; {len(included)}] = [\n"
    text += "\n".join(definitions) + ("\n" if definitions else "") + "];\n"
    return text


def load(source: pathlib.Path, supplement: pathlib.Path = None, j1939: pathlib.Path = None) -> tuple:
    """The merged database the tables are written from, the SHA-256 of the NMEA 2000 database and that of the
    supplement when it has entries."""
    data = source.read_bytes()
    database = json.loads(data.decode("utf-8"))
    if j1939 is not None:
        theirs = read_json(j1939)
        database = take_j1939(database, theirs[0])
        database[J1939_FILE] = (theirs[0]["Version"], theirs[1])
    supplement_sha = None
    if supplement is not None:
        extra, sha = read_json(supplement)
        database = merge(database, extra)
        if any(extra.values()):
            supplement_sha = sha
    return database, (hashlib.sha256(data).hexdigest(), supplement_sha)


def read_json(path: pathlib.Path) -> tuple:
    try:
        data = path.read_bytes()
        return json.loads(data.decode("utf-8")), hashlib.sha256(data).hexdigest()
    except (OSError, ValueError) as error:
        raise GeneratorError(f"{path.name}: cannot be read: {error}") from error


def main(argv: list, source: pathlib.Path = SOURCE, output: pathlib.Path = OUTPUT, supplement: pathlib.Path = None, j1939: pathlib.Path = None) -> int:
    """`supplement` and `j1939` default to the repository's when the source is the vendored database, and to
    none otherwise."""
    if source == SOURCE:
        supplement = supplement or SUPPLEMENT
        j1939 = j1939 or J1939_SOURCE
    unknown = [a for a in argv if a != "--check"]
    if unknown:
        print(f"unknown option {unknown[0]!r}; usage: gen_pgn_tables.py [--check]", file=sys.stderr)
        return 2
    check = "--check" in argv
    if not source.is_file():
        print(f"{source} is missing: run tools/fetch_third_party_data.py fetch canboat-pgn-database", file=sys.stderr)
        return 1
    try:
        database, (sha256, supplement_sha) = load(source, supplement, j1939)
        outputs = [
            (output, render(database, sha256, supplement_sha)),
            (output.with_name("fields.rs"), render_fields(database, sha256, supplement_sha)),
        ]
    except GeneratorError as error:
        print(f"{source.name}: {error}", file=sys.stderr)
        return 1
    if check:
        status = 0
        for path, text in outputs:
            current = path.read_bytes().decode("utf-8") if path.is_file() else None
            if current != text:
                print(f"{path} is not what the generator writes: run python3 tools/gen_pgn_tables.py", file=sys.stderr)
                status = 1
            else:
                print(f"{path.name} is current.")
        return status
    for path, text in outputs:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode("utf-8"))
        print(f"wrote {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
