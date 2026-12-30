#!/usr/bin/env python3
"""Generates the S-57 to S-101 conversion tables of `chart-compiler` (SPEC-0202).

    python3 tools/gen_s101_tables.py                        # write table.rs from the conversion rules
    python3 tools/gen_s101_tables.py --catalogue FC.xml     # also write values.rs, and check the rules
    python3 tools/gen_s101_tables.py --check                # fail if a file is not what would be written

The rules are `data/s101/s57-conversion.json`, written by hand from S-65 Annex B, with the clause of
each. The allowed values come from the S-101 Feature Catalogue, which is IHO material and is not in
the repository: download it and name it with `--catalogue`. The rules record the SHA-256 of the file
that `values.rs` was made from.

A new edition of the catalogue: download it, run with `--catalogue` and `--accept`, and mend what is
reported as gone. A new edition of the guidance: edit the rules from its list of changes.
"""

import argparse
import hashlib
import json
import pathlib
import sys
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parent.parent
RULES = ROOT / "data" / "s101" / "s57-conversion.json"
OUTPUT = ROOT / "crates" / "chart-compiler" / "src" / "s57" / "convert"

SHAPES = {"point": "Shape::Point", "line": "Shape::Line", "area": "Shape::Area"}
WHEN_KEYS = {"geometry", "has", "lists", "text", "prefix"}
RULE_KEYS = {"clause", "features", "drop", "paths", "values", "texts", "phrases"}


class Bad(Exception):
    """The rules or the catalogue say something that cannot be used."""


def quoted(text):
    return json.dumps(text, ensure_ascii=False)


def sliced(items):
    return "&[" + ", ".join(items) + "]"


def parts(pairs):
    return sliced(f"({quoted(path)}, {quoted(value)})" for path, value in pairs)


class Rules:
    def __init__(self, data):
        self.data = data
        self.classes = {entry[1]: entry for entry in data["classes"]}
        self.attributes = {entry[1]: entry for entry in data["attributes"]}

    def number(self, acronym, table=None):
        table = self.attributes if table is None else table
        if acronym not in table:
            raise Bad(f"{acronym} is not in the list of the rules")
        return table[acronym][0]

    def numbers(self, acronyms):
        return sliced(str(self.number(a)) for a in acronyms)


def table_of(rules, name, entries, reasons):
    out = [f"#[rustfmt::skip]\npub(super) const {name}: &[(u16, &str, To)] = &["]
    for entry in sorted(entries):
        number, acronym, target = entry[0], entry[1], entry[2]
        if target is None:
            to = f"Not({reasons[entry[3]]})"
        else:
            to = f"Is({quoted(target)})"
        out.append(f"    ({number}, {quoted(acronym)}, {to}),")
    out.append("];")
    return out


def when_of(rules, when):
    unknown = set(when) - WHEN_KEYS
    if unknown:
        raise Bad(f"unknown condition {sorted(unknown)}")
    fields = []
    if "geometry" in when:
        fields.append("geometry: " + sliced(SHAPES[s] for s in when["geometry"]))
    if "has" in when:
        fields.append("has: " + rules.numbers(when["has"]))
    if "lists" in when:
        fields.append("lists: " + sliced(
            f"({rules.number(a)}, {sliced(str(c) for c in codes)})"
            for a, codes in when["lists"].items()))
    if "text" in when:
        fields.append("text: " + sliced(
            f"({rules.number(a)}, {sliced(quoted(t) for t in texts)})"
            for a, texts in when["text"].items()))
    if "prefix" in when:
        fields.append("prefix: " + sliced(
            f"({rules.number(a)}, {quoted(t)})" for a, t in when["prefix"].items()))
    if len(fields) == len(("geometry", "has", "lists", "text", "prefix")):
        return "When { " + ", ".join(fields) + " }"
    return "When { " + ", ".join(fields + ["..ALWAYS"]) + " }"


def target_of(target):
    if isinstance(target, str):
        return f"Target::Code({int(target)})"
    return f"Target::Parts({parts(target)})"


def rule_of(rules, rule):
    unknown = set(rule) - RULE_KEYS
    if unknown:
        raise Bad(f"unknown key {sorted(unknown)} in a rule")
    values = sliced(
        f"({rules.number(a)}, " + sliced(
            f"({int(code)}, {target_of(target)})" for code, target in codes.items()) + ")"
        for a, codes in rule.get("values", {}).items())
    texts = sliced(
        f"({rules.number(a)}, " + sliced(
            f"({quoted(start)}, {parts(target)})" for start, target in starts.items()) + ")"
        for a, starts in rule.get("texts", {}).items())
    phrases = sliced(
        f"({rules.number(a)}, " + sliced(
            f"({quoted(phrase)}, {parts(target)})" for phrase, target in found.items()) + ")"
        for a, found in rule.get("phrases", {}).items())
    return (
        "    Rule {\n"
        f"        features: {sliced(quoted(f) for f in rule.get('features', []))},\n"
        f"        drop: {rules.numbers(rule.get('drop', []))},\n"
        f"        paths: {sliced(f'({rules.number(a)}, {quoted(p)})' for a, p in rule.get('paths', {}).items())},\n"
        f"        values: {values},\n"
        f"        texts: {texts},\n"
        f"        phrases: {phrases},\n"
        "    },"
    )


def render_table(data):
    """The text of `table.rs`."""
    rules = Rules(data)
    reasons = {}
    for entry in data["classes"] + data["attributes"]:
        if entry[2] is None:
            reasons.setdefault(entry[3], f"R{len(reasons)}")
    out = [
        "// @generated by tools/gen_s101_tables.py from data/s101/s57-conversion.json. Do not edit.",
        f"//! What S-57 edition 3.1 becomes in S-101 by {data['guidance']} (SPEC-0202).",
        "",
        "use super::{ALWAYS, Rule, Shape, Target, To, TypeRule, When};",
        "use To::{Is, Not};",
        "",
    ]
    out += [f"const {name}: &str = {quoted(reason)};" for reason, name in reasons.items()]
    out += ["", "/// The object classes: number, acronym and what each becomes."]
    out += table_of(rules, "CLASSES", data["classes"], reasons)
    out += ["", "/// The attributes: number, acronym and what each becomes."]
    out += table_of(rules, "ATTRIBUTES", data["attributes"], reasons)
    out += [
        "",
        "/// The feature types that attributes and geometry choose; the first that holds wins.",
        "#[rustfmt::skip]",
        "pub(super) const TYPES: &[TypeRule] = &[",
    ]
    for rule in data["types"]:
        feature = rule["feature"]
        chosen = "None" if feature is None else f"Some({quoted(feature)})"
        classes = sliced(str(rules.number(c, rules.classes)) for c in rule["class"])
        out.append(
            "    TypeRule {\n"
            f"        classes: {classes},\n"
            f"        when: {when_of(rules, rule['when'])},\n"
            f"        feature: {chosen},\n"
            f"        set: {parts(rule.get('set', []))},\n"
            "    },"
        )
    out += [
        "];",
        "",
        "/// What differs on some feature types; for all where none is named. The first that names",
        "/// an attribute's code or path wins.",
        "#[rustfmt::skip]",
        "pub(super) const RULES: &[Rule] = &[",
    ]
    everywhere = {"clause": "4", "values": data["values"]}
    out += [rule_of(rules, rule) for rule in data["features"] + [everywhere]]
    zones = data["zones"]
    out += [
        "];",
        "",
        "/// What a zone of confidence says, on the feature type that states it.",
        f"pub(super) const ZONE_FEATURE: &str = {quoted(zones['feature'])};",
        f"pub(super) const ZONE_ATTRIBUTE: u16 = {rules.number(zones['attribute'])};",
        "#[rustfmt::skip]",
        "pub(super) const ZONES: &[(u32, &[(&str, &str)])] = &[",
    ]
    out += [f"    ({int(code)}, {parts(found)})," for code, found in zones["codes"].items()]
    marks = data["topmarks"]
    out += [
        "];",
        "",
        "/// The feature types whose topmark is nested in them.",
        "#[rustfmt::skip]",
        f"pub(super) const CARRIES_TOPMARK: &[&str] = {sliced(quoted(f) for f in marks['carried_by'])};",
        "",
        "/// The feature types on which a topmark is a daymark of its own.",
        "#[rustfmt::skip]",
        f"pub(super) const DAYMARK_ON: &[&str] = {sliced(quoted(f) for f in marks['daymark_on'])};",
    ]
    return "\n".join(out) + "\n"


class Catalogue:
    """What the rules need of a Feature Catalogue."""

    def __init__(self, text):
        self.enumerations, self.features = {}, {}
        self.simple, self.complex = set(), {}
        for group in ET.fromstring(text):
            for item in group:
                kind = local(item.tag)
                code = child_text(item, "code")
                if kind == "S100_FC_SimpleAttribute":
                    self.simple.add(code)
                    if child_text(item, "valueType") == "enumeration":
                        listed = [int(child_text(v, "code"))
                                  for values in children(item, "listedValues") for v in values]
                        self.enumerations[code] = sorted(listed)
                elif kind == "S100_FC_ComplexAttribute":
                    self.complex[code] = [b[0] for b in bindings(item, "subAttributeBinding")]
                elif kind == "S100_FC_FeatureType":
                    self.features[code] = bindings(item, "attributeBinding")

    def path_fault(self, path):
        names = [part.split("[")[0] for part in path.split(".")]
        for at, name in enumerate(names):
            if name not in self.simple and name not in self.complex:
                return f"{path}: no attribute {name}"
            if at and name not in self.complex.get(names[at - 1], []):
                return f"{path}: {names[at - 1]} has no {name}"
        return None

    def faults(self, data):
        """Each name of the rules that the catalogue does not have, or has no place for."""
        found = []
        attributes = {entry[1]: entry[2] for entry in data["attributes"]}

        def feature(name):
            if name not in self.features:
                found.append(f"no feature type {name}")
                return False
            return True

        def path(value, on):
            fault = self.path_fault(value)
            if fault:
                found.append(fault)
                return
            head = value.split(".")[0]
            for name in on:
                if name in self.features and head not in [b[0] for b in self.features[name]]:
                    found.append(f"{value}: not bound to {name}")

        def pairs(targets, on):
            for where, value in targets:
                path(where, on)
                listed = self.enumerations.get(where.split(".")[-1])
                if listed is not None and int(value) not in listed:
                    found.append(f"{where}: no value {value}")

        for entry in data["classes"]:
            if entry[2] is not None:
                feature(entry[2])
        for entry in data["attributes"]:
            if entry[2] is not None:
                path(entry[2], [])
        for rule in data["types"]:
            on = []
            if rule["feature"] is not None and feature(rule["feature"]):
                on = [rule["feature"]]
            pairs(rule.get("set", []), on)
        for rule in data["features"]:
            on = [f for f in rule.get("features", []) if feature(f)]
            for where in rule.get("paths", {}).values():
                path(where, on)
            for acronym, codes in rule.get("values", {}).items():
                for target in codes.values():
                    if not isinstance(target, str):
                        pairs(target, on)
                        continue
                    where = rule.get("paths", {}).get(acronym) or attributes.get(acronym)
                    pairs([(where, target)], on)
            for starts in rule.get("texts", {}).values():
                for target in starts.values():
                    pairs(target, on)
            for found_in in rule.get("phrases", {}).values():
                for target in found_in.values():
                    for where, value in target:
                        if value == "{}":
                            path(where, on)
                        else:
                            pairs([(where, value)], on)
        zones = data.get("zones")
        if zones and feature(zones["feature"]):
            for target in zones["codes"].values():
                pairs(target, [zones["feature"]])
        for codes in data["values"].values():
            for target in codes.values():
                if not isinstance(target, str):
                    pairs(target, [])
        for name in data["topmarks"]["carried_by"] + data["topmarks"]["daymark_on"]:
            feature(name)
        return found


def local(tag):
    return tag.split("}")[-1]


def children(element, name):
    return [c for c in element if local(c.tag) == name]


def child_text(element, name):
    found = children(element, name)
    return (found[0].text or "").strip() if found else ""


def bindings(item, name):
    """The attributes an item binds, with the values it permits."""
    out = []
    for binding in children(item, name):
        attribute = children(binding, "attribute")[0].get("ref")
        permitted = [int(p.text) for group in children(binding, "permittedValues") for p in group]
        out.append((attribute, permitted))
    return out


def mask(codes):
    bits = 0
    for code in codes:
        if not 0 < code < 64:
            raise Bad(f"code {code} does not fit the mask")
        bits |= 1 << code
    return f"0x{bits:x}"


def render_values(catalogue, edition):
    """The text of `values.rs`."""
    out = [
        "// @generated by tools/gen_s101_tables.py from the S-101 Feature Catalogue. Do not edit.",
        f"//! The values that S-101 edition {edition} allows, as bits: bit n for code n.",
        "",
        "/// The codes an enumeration lists, whatever the feature.",
        "#[rustfmt::skip]",
        "pub(super) const LISTED: &[(&str, u64)] = &[",
    ]
    for name, listed in sorted(catalogue.enumerations.items()):
        out.append(f"    ({quoted(name)}, {mask(listed)}),")
    fewer = {}
    for feature, bound in catalogue.features.items():
        for attribute, permitted in bound:
            listed = catalogue.enumerations.get(attribute)
            if permitted and listed and set(permitted) != set(listed):
                key = (attribute, mask(p for p in permitted if p in listed))
                fewer.setdefault(key, []).append(feature)
    out += [
        "];",
        "",
        "/// Where a feature type allows fewer: the attribute, the codes and the types.",
        "#[rustfmt::skip]",
        "pub(super) const PERMITTED: &[(&str, u64, &[&str])] = &[",
    ]
    for (attribute, bits), features in sorted(fewer.items()):
        names = sliced(quoted(f) for f in sorted(features))
        out.append(f"    ({quoted(attribute)}, {bits}, {names}),")
    out.append("];")
    return "\n".join(out) + "\n"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--catalogue", type=pathlib.Path, help="the S-101 Feature Catalogue XML")
    parser.add_argument("--accept", action="store_true", help="record a catalogue that differs")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args(argv)
    try:
        data = json.loads(RULES.read_text(encoding="utf-8"))
        outputs = {OUTPUT / "table.rs": render_table(data)}
        if args.catalogue:
            raw = args.catalogue.read_bytes()
            digest = hashlib.sha256(raw).hexdigest()
            if digest != data["catalogue"]["sha256"]:
                if not args.accept:
                    raise Bad(f"{args.catalogue} is not the recorded catalogue; see --accept")
                text = RULES.read_text(encoding="utf-8")
                RULES.write_text(text.replace(data["catalogue"]["sha256"], digest), encoding="utf-8")
            catalogue = Catalogue(raw)
            faults = catalogue.faults(data)
            if faults:
                raise Bad("\n".join(faults))
            outputs[OUTPUT / "values.rs"] = render_values(catalogue, data["catalogue"]["edition"])
    except Bad as fault:
        print(fault, file=sys.stderr)
        return 1
    stale = [p for p, text in outputs.items()
             if not p.exists() or p.read_text(encoding="utf-8") != text]
    if args.check:
        for path in stale:
            print(f"{path.relative_to(ROOT)} is not what the rules give", file=sys.stderr)
        return 1 if stale else 0
    for path in stale:
        path.write_text(outputs[path], encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
