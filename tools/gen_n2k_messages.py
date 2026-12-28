#!/usr/bin/env python3
"""Generates the typed messages of `ingest::n2k::typed::messages` from the vendored canboat database (SPEC-0128).

    python3 tools/gen_n2k_messages.py            # write the files
    python3 tools/gen_n2k_messages.py --check    # fail if a file is not what would be written

`data/nmea2000/messages.json` chooses the definitions, in groups: by number (`pgns`) or, for the numbers
each manufacturer lays out for itself, by manufacturer code (`manufacturers`). A chosen definition becomes a
struct with one field per field of the database, under the database's identifier. The database is read and
merged with the supplement exactly as `gen_pgn_tables.py` does, so both agree.
"""

import json
import pathlib
import re
import subprocess
import sys

import gen_pgn_tables as tables

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHOICE = ROOT / "data" / "nmea2000" / "messages.json"
OUTPUT = ROOT / "crates" / "ingest" / "src" / "n2k" / "typed"

# Fields that say which definition it is, or carry nothing.
HEADER_IDS = {"manufacturerCode", "industryCode"}
SKIPPED_KINDS = {"RESERVED", "SPARE"}
BOOLEAN_TABLES = {"OFF_ON", "YES_NO"}
# Fields whose "out of range" and "reserved" mean something of their own (#500): the message says so
# beside the value, which is absent for them.
KEEPS_SENTINEL = {(129029, "method"), (129283, "xteMode")}
# Numbers whose manufacturer field is a value, not the header that says which definition it is.
MAKER_IS_A_VALUE = {60928}
KEYWORDS = {"type", "move", "match", "ref", "mod", "loop", "use", "in", "box", "final", "yield", "override", "priv"}

# The Rust type and the reader of each form a field takes.
FORMS = {
    "flag": ("Option<bool>", "flag"),
    "named": ("Option<Named>", "named"),
    "bits": ("Option<u64>", "code"),
    "quantity": ("Option<f64>", "quantity"),
    "count": ("Option<u64>", "count"),
    "signed": ("Option<i64>", "signed"),
    "code": ("Option<u64>", "code"),
    "text": ("Option<String>", "text"),
    "bytes": ("Option<Vec<u8>>", "bytes"),
    "any": ("Option<AnyValue>", "any"),
}


def is_proprietary(pgn: int) -> bool:
    return pgn == 61184 or 65280 <= pgn <= 65535 or pgn == 126720 or 130816 <= pgn <= 131071


def manufacturer_of(entry: dict):
    for field in entry.get("Fields", []):
        if field["Id"] == "manufacturerCode":
            return field.get("Match")
    return None


def carried(entry: dict) -> list:
    """The fields of a definition that a message holds."""
    return [
        f
        for f in entry.get("Fields", [])
        if f["FieldType"] not in SKIPPED_KINDS
        and (f["Id"] not in HEADER_IDS or entry["PGN"] in MAKER_IS_A_VALUE)
        # The decoder joins it to `spn` (SPEC-0176).
        and not (entry.get(tables.J1939_MARK) and f["Id"] == "spnHigh")
        and f.get("Match") is None
    ]


def eligible(entry: dict) -> bool:
    """Whether a definition gets a message. Not the fallback rows, which describe ranges; not one that only
    carries a field of unnamed data; not a number each
    manufacturer lays out for itself without a manufacturer to match, since any sender's message would be read
    as this one; and not a group function, whose values are fields of another definition (SPEC-0093)."""
    if entry.get("Fallback") or all(f["Id"] == "data" for f in carried(entry)):
        return False
    # A definition the field tables leave out has no message: nothing could fill it.
    if entry.get("RepeatingFieldSet2Size") and not tables.is_nested(entry):
        return False
    if is_proprietary(entry["PGN"]) and manufacturer_of(entry) is None:
        return False
    return not any(f["FieldType"] == "VARIABLE" for f in entry["Fields"])


def chosen(database: dict, group: dict) -> list:
    """The definitions of a group that names them, sorted by number and in the database's order within one."""
    numbers = set(group.get("pgns", []))
    makers = set(group.get("manufacturers", []))
    out = []
    for entry in database["PGNs"]:
        if not eligible(entry):
            continue
        pgn = entry["PGN"]
        if is_proprietary(pgn):
            if int(manufacturer_of(entry)) in makers:
                out.append(entry)
        elif pgn in numbers:
            out.append(entry)
    missing = numbers - {e["PGN"] for e in out}
    if missing:
        raise tables.GeneratorError(f"no definition with a message for PGN {sorted(missing)}")
    return sorted(out, key=lambda e: e["PGN"])


def grouped(database: dict, choice: dict) -> list:
    """(name, definitions) of every group. The group with `rest` takes what no other group names, so a
    definition the database or the supplement gains has a message without anyone listing it."""
    groups = {name: chosen(database, group) for name, group in choice.items() if not group.get("rest")}
    named = {e["Id"] for entries in groups.values() for e in entries}
    rest = [name for name, group in choice.items() if group.get("rest")]
    if len(rest) != 1:
        raise tables.GeneratorError("exactly one group takes the rest")
    groups[rest[0]] = sorted(
        (e for e in database["PGNs"] if eligible(e) and e["Id"] not in named), key=lambda e: e["PGN"]
    )
    return sorted(groups.items())


def pascal(text: str) -> str:
    words = re.findall(r"[A-Za-z0-9]+", text)
    name = "".join(w[0].upper() + w[1:] for w in words)
    return name if name[:1].isalpha() else f"Pgn{name}"


def snake(text: str) -> str:
    name = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", text)
    name = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1_\2", name)
    name = re.sub(r"[^A-Za-z0-9]+", "_", name).strip("_").lower()
    if not name[:1].isalpha():
        name = f"field_{name}"
    return f"{name}_" if name in KEYWORDS else name


def form(field: dict) -> str:
    kind = field["FieldType"]
    bits = field.get("BitLength") or 0
    if kind == "LOOKUP":
        return "flag" if field.get("LookupEnumeration") in BOOLEAN_TABLES else "named"
    if kind == "INDIRECT_LOOKUP" or kind == "DYNAMIC_FIELD_KEY":
        return "named"
    if kind == "BITLOOKUP":
        return "bits"
    if kind in ("TIME", "DURATION", "FLOAT"):
        return "quantity"
    if kind in ("NUMBER", "DATE"):
        plain = not field.get("Unit") and field.get("Resolution", 1) == 1 and not field.get("Offset")
        if not plain:
            return "quantity"
        if bits > 52:
            return "code"
        return "signed" if tables.is_signed(field, bits) else "count"
    if kind in ("MMSI", "PGN", "ADDRESS", "DECIMAL", "DYNAMIC_FIELD_LENGTH", "FIELD_INDEX"):
        return "code"
    if kind.startswith("STRING"):
        return "text"
    if kind in ("BINARY", "ISO_NAME"):
        return "bytes"
    if kind in ("DYNAMIC_FIELD_VALUE", "VARIABLE"):
        return "any"
    raise tables.GeneratorError(f"field {field['Id']}: type {kind} has no typed form")


def split(entry: dict) -> tuple:
    """The plain fields of a definition, the fields of its repeating set, and those of them that are in a
    set inside it."""
    start = entry.get("RepeatingFieldSet1StartField")
    size = entry.get("RepeatingFieldSet1Size") or 0
    everything = entry.get("Fields", [])
    if entry.get("RepeatingFieldSet2Size") and not tables.is_nested(entry):
        raise tables.GeneratorError(f"{entry['Id']}: a second repeating set has no typed form")
    variable = any(f["FieldType"].startswith(("STRING_L", "DYNAMIC", "VARIABLE")) or f.get("BitLengthVariable")
                   for f in everything)
    if start and not variable and start - 1 + size < len(everything):
        raise tables.GeneratorError(f"{entry['Id']}: fields after a repeating set of fixed layout are not read")
    in_set = {f["Id"] for f in everything[start - 1 : start - 1 + size]} if start else set()
    deeper = entry.get("RepeatingFieldSet2StartField") if tables.is_nested(entry) else None
    in_records = {f["Id"] for f in everything[deeper - 1 : start - 1 + size]} if deeper else set()
    fields = carried(entry)
    return (
        [f for f in fields if f["Id"] not in in_set],
        [f for f in fields if f["Id"] in in_set and f["Id"] not in in_records],
        [f for f in fields if f["Id"] in in_records],
    )


def doc(field: dict) -> str:
    unit = field.get("Unit")
    note = ""
    if unit:
        si = {"deg": "rad", "semi-circle": "rad", "semi-circle/s": "rad/s", "%": "ratio", "L": "m3",
              "L/h": "m3/s", "km/h": "m/s", "kWh": "J", "Ah": "C", "rpm": "rad/s", "Pa/hr": "Pa/s"}
        note = f", {si.get(unit, unit)}"
    name = re.sub(r"[^ -~]|[\[\]<>`*]", " ", field.get("Name") or field["Id"])
    return f"{' '.join(name.split())}{note}."


def members(fields: list) -> list:
    seen, out = set(), []
    for field in fields:
        name = snake(field["Id"])
        if name in seen or name == "items":
            raise tables.GeneratorError(f"field {field['Id']}: its name is taken")
        seen.add(name)
        out.append((name, field))
    return out


def render_struct(name: str, what: str, fields: list, item: str, pgn: int = 0, record: str = "") -> list:
    lines = [f"/// {what}", "#[derive(Debug, Clone, PartialEq)]", f"pub struct {name} {{"]
    for member, field in members(fields):
        lines += [f"    /// {doc(field)}", f"    pub {member}: {FORMS[form(field)][0]},"]
        if (pgn, field["Id"]) in KEEPS_SENTINEL:
            lines += [
                f"    /// Whether `{member}` was sent as \"out of range\" or \"reserved\".",
                f"    pub {member}_sentinel: bool,",
            ]
    if item:
        lines += ["    /// The repeating set, in order.", f"    pub items: Vec<{item}>,"]
    if record:
        lines += ["    /// The inner repeating set, in order.", f"    pub records: Vec<{record}>,"]
    return lines + ["}", ""]


def render_group(group: str, entries: list, sha256: str) -> str:
    lines = [
        "// GENERATED by tools/gen_n2k_messages.py. DO NOT EDIT: change data/nmea2000/messages.json or the",
        "// generator and run it again (SPEC-0128).",
        "//",
        f"// Source: the canboat database, SHA-256 {sha256}, Apache License 2.0;",
        "// its notice is at the top of ../../pgn/fields.rs.",
        "",
        "use super::read::*;",
        "use crate::n2k::typed::Decoded;",
        "",
    ]
    for entry in entries:
        name = pascal(entry["Id"])
        plain, repeated, records = split(entry)
        item = f"{name}Item" if repeated else ""
        record = f"{name}Record" if records else ""
        title = " ".join(re.sub(r"[^ -~]|[\[\]<>`*]", " ", entry["Description"]).split())
        if record:
            lines += render_struct(record, f"One record of [`{item}`].", records, "")
        if item:
            lines += render_struct(item, f"One repetition of [`{name}`].", repeated, "", record=record)
        lines += render_struct(name, f"PGN {entry['PGN']}: {title}.", plain, item, entry["PGN"])
        lines += [f"pub(super) fn {snake(entry['Id'])}(d: &Decoded<'_>) -> {name} {{"]
        if not plain and not item:
            raise tables.GeneratorError(f"{entry['Id']}: nothing to hold")
        lines += [f"    {name} {{"]
        for member, field in members(plain):
            lines.append(f"        {member}: {FORMS[form(field)][1]}(d, \"{field['Id']}\", 0),")
            if (entry["PGN"], field["Id"]) in KEEPS_SENTINEL:
                lines.append(f"        {member}_sentinel: sentinel(d, \"{field['Id']}\"),")
        if item:
            ids = ", ".join(f"\"{f['Id']}\"" for f in repeated)
            lines += [f"        items: (0..repetitions(d, &[{ids}]))"]
            if record:
                lines += ["            .map(|n| {", "                let d = &table(d, n);",
                          "                let n = 0;", f"                {item} {{"]
            else:
                lines += [f"            .map(|n| {item} {{"]
            for member, field in members(repeated):
                lines.append(f"                {member}: {FORMS[form(field)][1]}(d, \"{field['Id']}\", n),")
            if record:
                ids = ", ".join(f"\"{f['Id']}\"" for f in records)
                lines += [f"                records: (0..repetitions(d, &[{ids}]))",
                          f"                    .map(|m| {record} {{"]
                for member, field in members(records):
                    lines.append(f"                        {member}: {FORMS[form(field)][1]}(d, \"{field['Id']}\", m),")
                lines += ["                    })", "                    .collect(),", "                }"]
                lines += ["            })", "            .collect(),"]
            else:
                lines += ["            })", "            .collect(),"]
        lines += ["    }", "}", ""]
    return "\n".join(lines).rstrip() + "\n"


def render_index(groups: list) -> str:
    """`groups` is a list of (name, definitions)."""
    every = [e for _, entries in groups for e in entries]
    ids = [e["Id"] for e in every]
    if len(ids) != len(set(ids)):
        raise tables.GeneratorError("a definition is in two groups")
    lines = [
        "// GENERATED by tools/gen_n2k_messages.py. DO NOT EDIT (SPEC-0128).",
        "",
        "//! Typed messages: one struct for each definition of the database and the",
        "//! supplement, grouped as `data/nmea2000/messages.json` says (SPEC-0137). A value that is not known is `None`, as in `typed`.",
        "",
        "mod read;",
    ]
    lines += [f"mod {name};" for name, _ in groups]
    lines += ["", "use super::Decoded;", "pub use read::{AnyValue, Named};"]
    lines += [f"pub use {name}::*;" for name, _ in groups]
    lines += ["", "/// A typed message of one definition.", "#[derive(Debug, Clone, PartialEq)]", "pub enum Message {"]
    for entry in every:
        name = pascal(entry["Id"])
        lines += [f"    /// PGN {entry['PGN']}.", f"    {name}(Box<{name}>),"]
    lines += ["}", ""]
    lines += [
        "/// Each definition that has a message: its number, its identifier and the values its first fields",
        "/// must have, as (bit offset, bit length, value).",
        "pub type Entry = (u32, &'static str, &'static [(u16, u16, u64)]);",
        "",
        "/// Every message.",
        "pub const MESSAGES: &[Entry] = &[",
    ]
    for entry in every:
        matched = ", ".join(
            f"({f['BitOffset']}, {f['BitLength']}, {int(f['Match'])})"
            for f in entry["Fields"]
            if f.get("Match") is not None
        )
        lines.append(f"    ({entry['PGN']}, \"{entry['Id']}\", &[{matched}]),")
    lines += ["];", ""]
    lines += [
        "/// The message a payload holds: the one way to read any definition. `None` when the number has no",
        "/// definition that the payload matches, or that definition has no message.",
        "pub fn decode(pgn: u32, payload: &[u8]) -> Option<Message> {",
        "    let mut decoded = crate::n2k::pgn::decode(pgn, payload)?;",
        "    crate::n2k::rules::apply(&mut decoded);",
        "    from_decoded(&decoded)",
        "}",
        "",
        "/// The message of fields already read and judged by the rules.",
        "pub(crate) fn from_decoded(d: &Decoded<'_>) -> Option<Message> {",
        "    Some(match (d.definition.pgn, d.definition.id) {",
    ]
    for name, entries in groups:
        for entry in entries:
            struct = pascal(entry["Id"])
            lines.append(
                f"        ({entry['PGN']}, \"{entry['Id']}\") => Message::{struct}(Box::new({name}::{snake(entry['Id'])}(d))),"
            )
    lines += ["        _ => return None,", "    })", "}", ""]
    return "\n".join(lines)


def rustfmt(text: str) -> str:
    run = subprocess.run(["rustfmt", "--emit=stdout", "--edition=2024"], input=text, capture_output=True, text=True, check=False)
    if run.returncode != 0:
        raise tables.GeneratorError(f"rustfmt: {run.stderr.strip()}")
    return run.stdout


def format_one(text: str) -> str:
    """Formats a file that declares modules: they are replaced while `rustfmt` reads it."""
    hidden = re.sub(r"^mod (\w+);$", r"// mod \1", text, flags=re.M)
    shown = re.sub(r"^// mod (\w+)$", r"mod \1;", rustfmt(hidden), flags=re.M)
    return rustfmt_order(shown)


def rustfmt_order(text: str) -> str:
    """`rustfmt` sorts a block of `mod` lines, so the generator writes them sorted."""
    lines = text.split("\n")
    at = [i for i, line in enumerate(lines) if re.match(r"mod \w+;$", line)]
    for i, line in zip(at, sorted(lines[i] for i in at)):
        lines[i] = line
    return "\n".join(lines)


def outputs() -> list:
    """(path, text) of every generated file."""
    database, (sha256, _) = tables.load(tables.SOURCE, tables.SUPPLEMENT, tables.J1939_SOURCE)
    choice = json.loads(CHOICE.read_text(encoding="utf-8"))
    groups, out = [], []
    for name, entries in grouped(database, choice):
        groups.append((name, entries))
        out.append((OUTPUT / "messages" / f"{name}.rs", rustfmt(render_group(name, entries, sha256))))
    out.append((OUTPUT / "messages.rs", format_one(render_index(groups)) + "\n#[cfg(test)]\nmod tests;\n"))
    return out


def main(argv: list) -> int:
    unknown = [a for a in argv if a != "--check"]
    if unknown:
        print(f"unknown option {unknown[0]!r}; usage: gen_n2k_messages.py [--check]", file=sys.stderr)
        return 2
    try:
        files = outputs()
    except tables.GeneratorError as error:
        print(f"gen_n2k_messages: {error}", file=sys.stderr)
        return 1
    status = 0
    expected = {path for path, _ in files}
    for path in sorted((OUTPUT / "messages").glob("*.rs")):
        if path not in expected and path.name not in ("read.rs", "tests.rs"):
            print(f"{path} belongs to no group of {CHOICE.name}: delete it", file=sys.stderr)
            status = 1
    for path, text in files:
        if "--check" in argv:
            current = path.read_text(encoding="utf-8") if path.is_file() else None
            if current != text:
                print(f"{path} is not what the generator writes: run python3 tools/gen_n2k_messages.py", file=sys.stderr)
                status = 1
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
            print(f"wrote {path}")
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
