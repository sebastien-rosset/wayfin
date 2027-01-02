//! What the chart store keeps of a feature besides its class and pieces (SPEC-0187).

#[cfg(test)]
mod tests;

use crate::model::{Attribute, Code, FeatureId, Link, Quality, Value, Values};
use crate::pieces::bytes::{Reader, Writer};

/// A feature without its geometry.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// The producer's identifier.
    pub id: FeatureId,
    /// Its class as the source wrote it.
    pub source: Code,
    /// Its S-101 feature type.
    pub name: Box<str>,
    /// Its typed values.
    pub values: Values,
    /// Every other attribute, under its S-101 name.
    pub attributes: Vec<Attribute>,
    /// Every attribute as an S-57 cell wrote it.
    pub written: Vec<Attribute>,
    /// Its links to other features.
    pub links: Vec<Link>,
    /// Each distinct quality of the positions that make it.
    pub qualities: Vec<Quality>,
}

impl Record {
    /// The attributes as the source told them: what an S-57 cell wrote, and otherwise the S-101
    /// attributes. Marks and lights are read from these (SPEC-0202).
    #[must_use]
    pub fn told(&self) -> &[Attribute] {
        if self.written.is_empty() {
            &self.attributes
        } else {
            &self.written
        }
    }
}

/// The tags of the three states of a value.
const ABSENT: u8 = 0;
const UNKNOWN: u8 = 1;
const GIVEN: u8 = 2;

fn value<T>(to: &mut Writer, value: &Value<T>, given: impl FnOnce(&mut Writer, &T)) {
    match value {
        Value::Absent => to.bytes.push(ABSENT),
        Value::Unknown => to.bytes.push(UNKNOWN),
        Value::Given(what) => {
            to.bytes.push(GIVEN);
            given(to, what);
        }
    }
}

fn read_value<T>(
    from: &mut Reader<'_>,
    given: impl FnOnce(&mut Reader<'_>) -> Option<T>,
) -> Option<Value<T>> {
    match from.byte()? {
        ABSENT => Some(Value::Absent),
        UNKNOWN => Some(Value::Unknown),
        GIVEN => given(from).map(Value::Given),
        _ => None,
    }
}

fn float(to: &mut Writer, number: &f64) {
    to.bytes.extend_from_slice(&number.to_le_bytes());
}

fn read_float(from: &mut Reader<'_>) -> Option<f64> {
    let (number, rest) = from.rest.split_first_chunk::<8>()?;
    from.rest = rest;
    // The store writes none that is not finite, and one would pass for a depth.
    Some(f64::from_le_bytes(*number)).filter(|number| number.is_finite())
}

fn text(to: &mut Writer, text: &str) {
    to.length(text.len());
    to.bytes.extend_from_slice(text.as_bytes());
}

fn read_text(from: &mut Reader<'_>) -> Option<String> {
    let length = from.length(1)?;
    let (text, rest) = from.rest.split_at_checked(length)?;
    from.rest = rest;
    String::from_utf8(text.to_vec()).ok()
}

/// A name that may not be there.
fn read_name(from: &mut Reader<'_>) -> Option<Option<Box<str>>> {
    let name = read_text(from)?;
    Some((!name.is_empty()).then(|| name.into()))
}

fn code(to: &mut Writer, code: &Code) {
    match code {
        Code::Number(number) => {
            to.bytes.push(0);
            to.number(u32::from(*number));
        }
        Code::Name(name) => {
            to.bytes.push(1);
            text(to, name);
        }
    }
}

fn read_code(from: &mut Reader<'_>) -> Option<Code> {
    match from.byte()? {
        0 => u16::try_from(from.number()?).ok().map(Code::Number),
        1 => Some(Code::Name(read_text(from)?.into())),
        _ => None,
    }
}

fn id(to: &mut Writer, id: FeatureId) {
    to.number(u32::from(id.agency));
    to.number(id.number);
    to.number(u32::from(id.subdivision));
}

fn read_id(from: &mut Reader<'_>) -> Option<FeatureId> {
    Some(FeatureId {
        agency: u16::try_from(from.number()?).ok()?,
        number: from.number()?,
        subdivision: u16::try_from(from.number()?).ok()?,
    })
}

fn quality(to: &mut Writer, quality: &Quality) {
    value(to, &quality.position, |to, &code| to.bytes.push(code));
    value(to, &quality.accuracy, float);
}

fn read_quality(from: &mut Reader<'_>) -> Option<Quality> {
    Some(Quality {
        position: read_value(from, |f| f.byte())?,
        accuracy: read_value(from, read_float)?,
    })
}

fn values(to: &mut Writer, v: &Values) {
    value(to, &v.depth_from, float);
    value(to, &v.depth_to, float);
    value(to, &v.contour_depth, float);
    value(to, &v.sounding_depth, float);
    value(to, &v.vertical_clearance, float);
    value(to, &v.closed_clearance, float);
    value(to, &v.open_clearance, float);
    value(to, &v.safe_clearance, float);
    value(to, &v.horizontal_clearance, float);
    value(to, &v.sounding_accuracy, float);
    value(to, &v.position_accuracy, float);
    value(to, &v.water_level, |to, &code| to.bytes.push(code));
    value(to, &v.exposition, |to, &code| to.bytes.push(code));
    value(to, &v.vertical_datum, |to, &code| to.bytes.push(code));
    value(to, &v.coverage_category, |to, &code| to.bytes.push(code));
    value(to, &v.zone_of_confidence, |to, &code| to.bytes.push(code));
    value(to, &v.sounding_quality, |to, codes| {
        to.length(codes.len());
        to.bytes.extend_from_slice(codes);
    });
    value(to, &v.scale_minimum, |to, &scale| to.number(scale));
    value(to, &v.depth_taken, float);
    value(to, &v.depth_beside, float);
}

fn read_values(from: &mut Reader<'_>) -> Option<Values> {
    // The fields are read in the order they are written in.
    Some(Values {
        depth_from: read_value(from, read_float)?,
        depth_to: read_value(from, read_float)?,
        contour_depth: read_value(from, read_float)?,
        sounding_depth: read_value(from, read_float)?,
        vertical_clearance: read_value(from, read_float)?,
        closed_clearance: read_value(from, read_float)?,
        open_clearance: read_value(from, read_float)?,
        safe_clearance: read_value(from, read_float)?,
        horizontal_clearance: read_value(from, read_float)?,
        sounding_accuracy: read_value(from, read_float)?,
        position_accuracy: read_value(from, read_float)?,
        water_level: read_value(from, |f| f.byte())?,
        exposition: read_value(from, |f| f.byte())?,
        vertical_datum: read_value(from, |f| f.byte())?,
        coverage_category: read_value(from, |f| f.byte())?,
        zone_of_confidence: read_value(from, |f| f.byte())?,
        sounding_quality: read_value(from, |from| {
            let length = from.length(1)?;
            let (codes, rest) = from.rest.split_at_checked(length)?;
            from.rest = rest;
            Some(codes.to_vec())
        })?,
        scale_minimum: read_value(from, |f| f.number())?,
        depth_taken: read_value(from, read_float)?,
        depth_beside: read_value(from, read_float)?,
    })
}

/// A list of things of at least `each` bytes.
fn read_list<T>(
    from: &mut Reader<'_>,
    each: usize,
    one: impl Fn(&mut Reader<'_>) -> Option<T>,
) -> Option<Vec<T>> {
    let length = from.length(each)?;
    (0..length).map(|_| one(from)).collect()
}

fn write_attributes(to: &mut Writer, attributes: &[Attribute]) {
    to.length(attributes.len());
    for attribute in attributes {
        code(to, &attribute.code);
        text(to, &attribute.text);
        to.bytes.push(u8::from(attribute.national));
    }
}

fn read_attributes(from: &mut Reader<'_>) -> Option<Vec<Attribute>> {
    read_list(from, 4, |from| {
        Some(Attribute {
            code: read_code(from)?,
            text: read_text(from)?,
            national: match from.byte()? {
                0 => false,
                1 => true,
                _ => return None,
            },
        })
    })
}

/// The record as bytes.
#[must_use]
pub fn encode(record: &Record) -> Vec<u8> {
    let mut to = Writer::new();
    id(&mut to, record.id);
    code(&mut to, &record.source);
    text(&mut to, &record.name);
    values(&mut to, &record.values);
    write_attributes(&mut to, &record.attributes);
    write_attributes(&mut to, &record.written);
    to.length(record.links.len());
    for link in &record.links {
        id(&mut to, link.target);
        // No name is an empty one.
        text(&mut to, link.association.as_deref().unwrap_or(""));
        text(&mut to, link.role.as_deref().unwrap_or(""));
    }
    to.length(record.qualities.len());
    for one in &record.qualities {
        quality(&mut to, one);
    }
    to.bytes
}

/// The record of the bytes, if they are one.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<Record> {
    let mut from = Reader::new(bytes);
    let record = Record {
        id: read_id(&mut from)?,
        source: read_code(&mut from)?,
        name: read_text(&mut from)?.into(),
        values: read_values(&mut from)?,
        attributes: read_attributes(&mut from)?,
        written: read_attributes(&mut from)?,
        links: read_list(&mut from, 4, |from| {
            Some(Link {
                target: read_id(from)?,
                association: read_name(from)?,
                role: read_name(from)?,
            })
        })?,
        qualities: read_list(&mut from, 2, read_quality)?,
    };
    from.rest.is_empty().then_some(record)
}

/// The quality as bytes.
#[must_use]
pub fn encode_quality(one: &Quality) -> Vec<u8> {
    let mut to = Writer::new();
    quality(&mut to, one);
    to.bytes
}

/// The quality of the bytes, if they are one.
#[must_use]
pub fn decode_quality(bytes: &[u8]) -> Option<Quality> {
    let mut from = Reader::new(bytes);
    let quality = read_quality(&mut from)?;
    from.rest.is_empty().then_some(quality)
}
