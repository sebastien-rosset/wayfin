//! S-57 classes and attributes as S-101 names them (SPEC-0202). It runs on what is left after the
//! update files, and changes nothing that the typed values are read from.

mod structure;
mod table;
mod values;

pub(super) use structure::build;

#[cfg(test)]
mod tests;

use chart::model::{Attribute, Code, Feature, Geometry};

use table::{
    ATTRIBUTES, CARRIES_TOPMARK, CLASSES, DAYMARK_ON, RULES, TYPES, ZONE_ATTRIBUTE, ZONE_FEATURE,
    ZONES,
};
use values::{LISTED, PERMITTED};

/// What a class or attribute becomes.
#[derive(Debug, Clone, Copy)]
pub(super) enum To {
    /// This S-101 feature type, or attribute with its path. Where S-101 splits it, the one taken
    /// when nothing chooses another.
    Is(&'static str),
    /// Nothing, for this reason: it keeps its S-57 acronym.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the tests check that each is given")
    )]
    Not(&'static str),
}

/// The geometry of a feature, as far as it chooses a feature type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Point,
    Line,
    Area,
}

/// What a feature must have for a type rule to take it. Each field that is not empty must hold.
struct When {
    geometry: &'static [Shape],
    /// One of these has a value.
    has: &'static [u16],
    /// Each lists one of its codes.
    lists: &'static [(u16, &'static [u32])],
    /// Each has one of these as a part of its text.
    text: &'static [(u16, &'static [&'static str])],
    /// Each starts so.
    prefix: &'static [(u16, &'static str)],
}

const ALWAYS: When = When {
    geometry: &[],
    has: &[],
    lists: &[],
    text: &[],
    prefix: &[],
};

struct TypeRule {
    classes: &'static [u16],
    when: When,
    /// `None` where S-101 has no feature for it.
    feature: Option<&'static str>,
    /// Attributes that the type needs, where nothing else gives them.
    set: &'static [(&'static str, &'static str)],
}

/// What one code of an attribute becomes.
enum Target {
    /// Another code of the same attribute.
    Code(u32),
    /// These attributes, which may be none.
    Parts(&'static [(&'static str, &'static str)]),
}

type Codes = &'static [(u32, Target)];
type Starts = &'static [(&'static str, &'static [(&'static str, &'static str)])];

/// What differs on some feature types.
struct Rule {
    /// The types; empty for all.
    features: &'static [&'static str],
    /// Attributes that are not converted.
    drop: &'static [u16],
    paths: &'static [(u16, &'static str)],
    values: &'static [(u16, Codes)],
    /// Texts that start so become these attributes.
    texts: &'static [(u16, Starts)],
    /// A part of a text that reads so also gives these attributes; `{}` stands for its number.
    phrases: &'static [(u16, Starts)],
}

/// A feature of an S-57 cell, converted.
pub(super) struct Converted {
    /// The S-101 feature type, or the S-57 acronym where there is none.
    pub name: Box<str>,
    /// The attributes under their S-101 names. Those that the typed values hold are not here.
    pub attributes: Vec<Attribute>,
    /// The S-57 numbers of attributes with a value that S-101 does not allow.
    pub disallowed: Vec<u16>,
}

const CATHAF: u16 = 30;
const CATPRA: u16 = 48;
const SOUACC: u16 = 144;
const RADWAL: u16 = 126;
const POSACC: u16 = 401;

/// The codes of a list, as S-57 writes it: one text with commas.
fn codes(text: &str) -> impl Iterator<Item = u32> + '_ {
    text.split(',').filter_map(|code| code.trim().parse().ok())
}

fn texts(written: &[Attribute], number: u16) -> impl Iterator<Item = &str> {
    written
        .iter()
        .filter(move |a| a.code == Code::Number(number) && !a.text.is_empty())
        .map(|a| a.text.as_str())
}

/// The parts of a note: between semicolons and lines, without the space and full stop around them.
fn segments(text: &str) -> impl Iterator<Item = &str> {
    text.split([';', '\n'])
        .map(|part| part.trim().trim_end_matches('.').trim_end())
}

/// The number that stands in the part where the phrase has `{n}`, or `{i}` for a whole one; the
/// part itself for a phrase with neither. `None` where the part does not read as the phrase.
fn read_as<'a>(part: &'a str, phrase: &str) -> Option<&'a str> {
    let Some((start, mark)) = phrase.split_once('{') else {
        return part.eq_ignore_ascii_case(phrase).then_some(part);
    };
    let (kind, end) = mark.split_once('}')?;
    let (head, rest) = part.split_at_checked(start.len())?;
    let (middle, tail) = rest.split_at_checked(rest.len().checked_sub(end.len())?)?;
    if !head.eq_ignore_ascii_case(start) || !tail.eq_ignore_ascii_case(end) {
        return None;
    }
    let middle = middle.trim();
    let number = if kind == "i" {
        middle.parse::<u32>().is_ok()
    } else {
        middle
            .parse::<f64>()
            .is_ok_and(|n| n.is_finite() && n >= 0.0)
    };
    number.then_some(middle)
}

fn holds(when: &When, shape: Option<Shape>, written: &[Attribute]) -> bool {
    (when.geometry.is_empty() || shape.is_some_and(|s| when.geometry.contains(&s)))
        && (when.has.is_empty()
            || when
                .has
                .iter()
                .any(|&number| texts(written, number).next().is_some()))
        && when.lists.iter().all(|&(number, wanted)| {
            texts(written, number).any(|text| codes(text).any(|c| wanted.contains(&c)))
        })
        && when.text.iter().all(|&(number, wanted)| {
            texts(written, number)
                .flat_map(segments)
                .any(|part| wanted.iter().any(|w| part.eq_ignore_ascii_case(w)))
        })
        && when
            .prefix
            .iter()
            .all(|&(number, start)| texts(written, number).any(|t| t.starts_with(start)))
}

fn of_class(class: u16) -> Option<(&'static str, To)> {
    let at = CLASSES.binary_search_by_key(&class, |entry| entry.0).ok()?;
    CLASSES.get(at).map(|entry| (entry.1, entry.2))
}

fn of_attribute(number: u16) -> Option<(&'static str, To)> {
    let at = ATTRIBUTES
        .binary_search_by_key(&number, |entry| entry.0)
        .ok()?;
    ATTRIBUTES.get(at).map(|entry| (entry.1, entry.2))
}

/// The path of the `index`th of a name, counted from 1: the index goes on the first part for a
/// name or a piece of information, which repeat as a whole, and on the last for a list.
fn repeated(path: &str, index: usize) -> Box<str> {
    if index < 2 {
        return path.into();
    }
    match path.split_once('.') {
        Some((first @ ("featureName" | "information" | "radarWaveLength"), rest)) => {
            format!("{first}[{index}].{rest}").into()
        }
        _ => format!("{path}[{index}]").into(),
    }
}

/// Whether the attribute allows the code on a feature of the type; `None` when it is not a list of
/// codes.
fn allowed(path: &str, kind: &str, code: u32) -> Option<bool> {
    let name = path.rsplit('.').next().unwrap_or(path);
    let at = LISTED.binary_search_by_key(&name, |entry| entry.0).ok()?;
    let (_, listed) = LISTED.get(at)?;
    let of_type = PERMITTED
        .iter()
        .find(|(listed, _, types)| *listed == name && types.contains(&kind))
        .map_or(*listed, |&(_, codes, _)| codes);
    Some(code < u64::BITS && of_type & (1 << code) != 0)
}

/// The rules that apply to a feature type, found once for each feature.
fn rules(kind: &str) -> Vec<&'static Rule> {
    RULES
        .iter()
        .filter(|rule| rule.features.is_empty() || rule.features.contains(&kind))
        .collect()
}

fn of_number<T>(list: &'static [(u16, T)], number: u16) -> Option<&'static T> {
    list.iter()
        .find(|entry| entry.0 == number)
        .map(|entry| &entry.1)
}

/// What the code of the attribute becomes on the type, where a rule says.
fn target(rules: &[&'static Rule], number: u16, code: u32) -> Option<&'static Target> {
    rules
        .iter()
        .filter_map(|rule| of_number(rule.values, number))
        .find_map(|codes| codes.iter().find(|entry| entry.0 == code))
        .map(|entry| &entry.1)
}

/// The S-101 form of a feature of the class with this geometry and these attributes as written. The
/// attributes of `typed` are already held by the typed values.
pub(super) fn convert(
    class: u16,
    shape: Option<Shape>,
    written: &[Attribute],
    typed: &[u16],
) -> Converted {
    let chosen = TYPES
        .iter()
        .find(|rule| rule.classes.contains(&class) && holds(&rule.when, shape, written));
    let table = of_class(class);
    let kind: Box<str> = match chosen {
        Some(rule) => rule.feature,
        None => match table {
            Some((_, To::Is(name))) => Some(name),
            _ => None,
        },
    }
    .or_else(|| table.map(|(acronym, _)| acronym))
    .map_or_else(|| class.to_string().into(), Into::into);
    let rules = rules(&kind);
    let mut out = Out {
        attributes: Vec::with_capacity(written.len()),
        counts: Vec::with_capacity(written.len()),
        opening: None,
    };
    let mut disallowed = Vec::new();
    // The one not in the national language first, so that it has the path without an index.
    let ordered = written
        .iter()
        .filter(|a| !a.national)
        .chain(written.iter().filter(|a| a.national));
    for attribute in ordered {
        let Code::Number(number) = attribute.code else {
            continue;
        };
        if typed.contains(&number) || rules.iter().any(|rule| rule.drop.contains(&number)) {
            continue;
        }
        if !write(&mut out, &rules, &kind, number, attribute) {
            disallowed.push(number);
        }
    }
    if *kind == *ZONE_FEATURE {
        zone(&mut out, written);
    }
    if let Some(rule) = chosen {
        for &(path, value) in rule.set {
            if !out.counts.iter().any(|held| held.0 == path) {
                out.push(path, value, false);
            }
        }
    }
    Converted {
        name: kind,
        attributes: out.attributes,
        disallowed,
    }
}

/// Writes what the zone of confidence says, but for an accuracy that is written itself.
fn zone(out: &mut Out, written: &[Attribute]) {
    let Some(code) = texts(written, ZONE_ATTRIBUTE).flat_map(codes).next() else {
        return;
    };
    let given = |number| texts(written, number).next().is_some();
    let (position, depth) = (given(POSACC), given(SOUACC));
    let parts = ZONES.iter().find(|zone| zone.0 == code);
    for &(path, value) in parts.map_or(&[][..], |zone| zone.1) {
        let replaced = (position && path.contains(".horizontalPositionUncertainty."))
            || (depth && path.contains(".verticalUncertainty."));
        if !replaced {
            out.push(path, value, false);
        }
    }
}

/// Writes one attribute as S-101 has it; false where it has a value that S-101 does not allow.
fn write(
    out: &mut Out,
    rules: &[&'static Rule],
    kind: &str,
    number: u16,
    attribute: &Attribute,
) -> bool {
    let (text, national) = (attribute.text.as_str(), attribute.national);
    let Some((acronym, to)) = of_attribute(number) else {
        // A number that Appendix A does not have is given once for each feature.
        out.push_named(number.to_string().into(), text, national);
        return true;
    };
    if number == RADWAL && kind == "RadarTransponderBeacon" {
        return wavelengths(out, text, national);
    }
    let started = rules
        .iter()
        .filter_map(|rule| of_number(rule.texts, number))
        .find_map(|starts| starts.iter().find(|entry| text.starts_with(entry.0)));
    if let Some(&(_, parts)) = started {
        out.push_all(parts, national);
        return true;
    }
    let ok = write_value(out, rules, kind, number, (acronym, to), attribute);
    // After the note itself, what its phrases say.
    for (phrase, parts) in rules
        .iter()
        .filter_map(|rule| of_number(rule.phrases, number))
        .flat_map(|phrases| phrases.iter())
    {
        for found in segments(text).filter_map(|part| read_as(part, phrase)) {
            for &(path, value) in *parts {
                out.push(path, if value == "{}" { found } else { value }, national);
            }
        }
    }
    ok
}

/// Writes `RADWAL`, lengths in metres each with its band (`0.03-X,0.10-S`); false where one does
/// not read so.
fn wavelengths(out: &mut Out, text: &str, national: bool) -> bool {
    let mut ok = true;
    for part in text.split(',').filter(|part| !part.trim().is_empty()) {
        let pair = part.trim().split_once('-');
        match pair.filter(|(length, band)| length.parse::<f64>().is_ok() && !band.is_empty()) {
            Some((length, band)) => {
                out.push("radarWaveLength.radarBand", band, national);
                out.push("radarWaveLength.waveLengthValue", length, national);
            }
            None => ok = false,
        }
    }
    ok
}

/// Writes the value of an attribute of Appendix A; false where S-101 does not allow it.
fn write_value(
    out: &mut Out,
    rules: &[&'static Rule],
    kind: &str,
    number: u16,
    (acronym, to): (&'static str, To),
    attribute: &Attribute,
) -> bool {
    let (text, national) = (attribute.text.as_str(), attribute.national);
    let name = rules
        .iter()
        .find_map(|rule| of_number(rule.paths, number))
        .copied()
        .or(match to {
            To::Is(name) => Some(name),
            To::Not(_) => None,
        });
    // Without a name of its own, only a rule converts it.
    let Some(name) = name else {
        let converted = codes(text)
            .map(|code| target(rules, number, code))
            .collect::<Option<Vec<_>>>();
        match converted {
            Some(targets) if !targets.is_empty() => {
                for found in targets {
                    if let Target::Parts(parts) = found {
                        out.push_all(parts, national);
                    }
                }
            }
            _ => out.push(acronym, text, national),
        }
        return true;
    };
    let listed = allowed(name, kind, 0).is_some();
    // A list of codes, or a text that a rule reads as codes.
    if text.is_empty() || !(listed || RULES.iter().any(|r| of_number(r.values, number).is_some())) {
        out.push(name, text, national);
        return true;
    }
    // Where a rule moves the attribute to another, only the codes it names mean the same.
    let only = (number == CATPRA && kind == "OffshoreProductionArea")
        || (number == CATHAF && kind == "StructureOverNavigableWater");
    let mut ok = true;
    for part in text.split(',') {
        let Ok(code) = part.trim().parse::<u32>() else {
            ok = false;
            continue;
        };
        let code = match target(rules, number, code) {
            Some(Target::Parts(parts)) => {
                out.push_all(parts, national);
                continue;
            }
            Some(&Target::Code(other)) => other,
            None if only => {
                ok = false;
                continue;
            }
            None => code,
        };
        if allowed(name, kind, code) == Some(true) {
            out.push(name, &code.to_string(), national);
        } else {
            ok = false;
        }
    }
    ok
}

struct Out {
    attributes: Vec<Attribute>,
    /// How many of each path are written: few, so a list.
    counts: Vec<(&'static str, usize)>,
    /// Where `openingBridge` is, so that many codes do not each search for it.
    opening: Option<usize>,
}

impl Out {
    fn push(&mut self, path: &'static str, text: &str, national: bool) {
        let count = match self.counts.iter_mut().find(|held| held.0 == path) {
            Some(held) => {
                held.1 += 1;
                held.1
            }
            None => {
                self.counts.push((path, 1));
                1
            }
        };
        self.push_named(repeated(path, count), text, national);
    }

    fn push_named(&mut self, name: Box<str>, text: &str, national: bool) {
        self.attributes.push(Attribute {
            code: Code::Name(name),
            text: text.to_owned(),
            national,
        });
    }

    fn push_all(&mut self, parts: &[(&'static str, &str)], national: bool) {
        for &(path, value) in parts {
            // Several codes of a bridge say whether it opens: it does if one says so.
            if path == "openingBridge"
                && let Some(held) = self.opening.and_then(|at| self.attributes.get_mut(at))
            {
                if value == "1" {
                    value.clone_into(&mut held.text);
                }
                continue;
            }
            if path == "openingBridge" {
                self.opening = Some(self.attributes.len());
            }
            self.push(path, value, national);
        }
    }
}

/// Writes each topmark as the `topmark` of the mark that stands where it does, and calls a topmark
/// that stands on what carries none a daymark. The topmark stays a feature of its own. One topmark
/// goes to one mark, so what is added is no more than what was read.
pub(super) fn nest_topmarks(features: &mut [Feature]) {
    let node = |feature: &Feature| match feature.geometry {
        Geometry::Point(node) => Some(node),
        _ => None,
    };
    let daymarks: std::collections::HashSet<usize> = features
        .iter()
        .filter(|f| DAYMARK_ON.contains(&&*f.name))
        .filter_map(node)
        .collect();
    let mut topmarks: std::collections::HashMap<usize, Vec<Attribute>> =
        std::collections::HashMap::new();
    for feature in features.iter_mut().filter(|f| &*f.name == "TOPMAR") {
        let Some(at) = node(feature) else {
            continue;
        };
        if daymarks.contains(&at) {
            feature.name = "Daymark".into();
            continue;
        }
        topmarks
            .entry(at)
            .or_insert_with(|| feature.attributes.iter().filter_map(nested).collect());
    }
    for feature in features
        .iter_mut()
        .filter(|f| CARRIES_TOPMARK.contains(&&*f.name))
    {
        if let Some(nested) = node(feature).and_then(|at| topmarks.remove(&at)) {
            feature.attributes.extend(nested);
        }
    }
}

/// An attribute of a topmark as the mark's `topmark` holds it.
fn nested(attribute: &Attribute) -> Option<Attribute> {
    let Code::Name(name) = &attribute.code else {
        return None;
    };
    let plain = name.split('[').next().unwrap_or(name);
    let path = if matches!(plain, "topmarkDaymarkShape" | "colour" | "colourPattern") {
        format!("topmark.{name}")
    } else if name.starts_with("information") && name.ends_with(".text") {
        "topmark.shapeInformation.text".to_owned()
    } else {
        return None;
    };
    Some(Attribute {
        code: Code::Name(path.into()),
        text: attribute.text.clone(),
        national: attribute.national,
    })
}
