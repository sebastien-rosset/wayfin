//! IEC 61174 RTZ route files, written and read (SPEC-0373). Pure; reading takes any bytes without
//! panicking.

use std::fmt::Write as _;

use engine_api::{Extras, Leg, LegMethod, Route, RoutePoint};
use geodesy::Position;
use quick_xml::XmlVersion;
use quick_xml::escape::escape;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};
use quick_xml::reader::NsReader;

use crate::gpx::{Document, Item, MAX_BYTES, MAX_FILE_POINTS, Refused};
use crate::library::check_route;

/// What every version's namespace begins with.
const NAMESPACE: &str = "http://www.cirm.org/RTZ/";
/// The versions that are read.
const VERSIONS: [&str; 3] = ["1/0", "1/1", "1/2"];
/// A nautical mile in metres.
const MILE: f64 = 1852.0;
/// The first distance, in nautical miles, that RTZ cannot say of a leg.
const XTD_LIMIT: f64 = 10.0;
/// The most elements inside one another.
const MAX_DEPTH: usize = 64;
/// The longest start tag, in bytes.
const MAX_TAG: usize = 65_536;
/// The name of a route that has none.
const UNNAMED: &str = "Route";

fn bad(why: impl ToString) -> Refused {
    Refused::NotRtz(why.to_string())
}

/// Whether the bytes are an XML document whose root is an RTZ route.
#[must_use]
pub fn is_rtz(bytes: &[u8]) -> bool {
    let Some(text) = std::str::from_utf8(bytes).ok() else {
        return false;
    };
    let mut reader = NsReader::from_str(text.strip_prefix('\u{feff}').unwrap_or(text));
    loop {
        let Ok((namespace, event)) = reader.read_resolved_event() else {
            return false;
        };
        match event {
            Event::Start(start) | Event::Empty(start) => {
                return start.local_name().as_ref() == "route"
                    && matches!(
                        namespace,
                        ResolveResult::Bound(Namespace(n)) if n.starts_with(NAMESPACE)
                    );
            }
            Event::Eof => return false,
            _ => {}
        }
    }
}

/// What a leg element, or that of the default waypoint, says.
#[derive(Debug, Clone, Default)]
struct Settings {
    method: Option<LegMethod>,
    port: Option<f64>,
    starboard: Option<f64>,
}

impl Settings {
    /// The leg these give, with what `or` says where they say nothing.
    fn leg(&self, or: &Self) -> Leg {
        let xtd = [self.port.or(or.port), self.starboard.or(or.starboard)]
            .into_iter()
            .flatten()
            .filter(|miles| *miles > 0.0)
            .reduce(f64::min);
        Leg {
            method: self.method.or(or.method).unwrap_or_default(),
            arrival_radius: None,
            cross_track_limit: xtd.map(|miles| miles * MILE),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tag {
    Route,
    Waypoints,
    Default,
    Waypoint,
    Other,
}

#[derive(Debug, Default)]
struct Walk {
    open: Vec<Tag>,
    roots: usize,
    name: String,
    default: Settings,
    /// The waypoint being read.
    point: String,
    position: Option<Position>,
    leg: Settings,
    points: Vec<(Position, String, Settings)>,
    broken: Option<&'static str>,
    dropped: usize,
}

fn attribute(start: &BytesStart<'_>, name: &str) -> Result<Option<String>, Refused> {
    let mut found = None;
    for attribute in start.attributes() {
        let attribute = attribute.map_err(bad)?;
        if attribute.key.as_ref() == name {
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(bad)?;
            found = Some(value.to_string());
        }
    }
    Ok(found)
}

impl Walk {
    fn settings(&mut self, start: &BytesStart<'_>) -> Result<Settings, Refused> {
        let mut broken = false;
        let mut distance = |name: &str| -> Result<Option<f64>, Refused> {
            Ok(attribute(start, name)?.and_then(|text| {
                let value = text.trim().parse::<f64>().ok();
                let value = value.filter(|v| v.is_finite() && *v >= 0.0);
                broken |= value.is_none();
                value
            }))
        };
        let port = distance("portsideXTD")?;
        let starboard = distance("starboardXTD")?;
        let method = match attribute(start, "geometryType")?.as_deref().map(str::trim) {
            None | Some("") => None,
            Some("Loxodrome") => Some(LegMethod::Rhumb),
            Some("Orthodrome") => Some(LegMethod::GreatCircle),
            Some(_) => {
                broken = true;
                None
            }
        };
        if broken {
            self.broken = Some("a leg setting cannot be read");
        }
        Ok(Settings {
            method,
            port,
            starboard,
        })
    }

    fn start(&mut self, namespace: bool, start: &BytesStart<'_>) -> Result<(), Refused> {
        if start.len() > MAX_TAG {
            return Err(bad("a tag that is too long"));
        }
        if self.open.len() >= MAX_DEPTH {
            return Err(bad("elements nested too deeply"));
        }
        // A malformed or repeated attribute is refused wherever it is.
        for found in start.attributes() {
            found.map_err(bad)?;
        }
        let local = start.local_name();
        let local = local.as_ref();
        let tag = match (self.open.last().copied(), local) {
            (None, "route") if namespace => {
                self.roots += 1;
                if self.roots > 1 {
                    return Err(bad("more than one root"));
                }
                Tag::Route
            }
            (None, _) => return Err(bad("the root is not an RTZ route")),
            (Some(Tag::Route), "routeInfo") => {
                self.name = attribute(start, "routeName")?.unwrap_or_default();
                Tag::Other
            }
            (Some(Tag::Route), "waypoints") => Tag::Waypoints,
            (Some(Tag::Route), "schedules" | "extensions")
            | (Some(Tag::Waypoints | Tag::Waypoint), "extensions") => {
                self.dropped += 1;
                Tag::Other
            }
            (Some(Tag::Waypoints), "defaultWaypoint") => Tag::Default,
            (Some(Tag::Waypoints), "waypoint") => {
                if self.points.len() >= MAX_FILE_POINTS {
                    return Err(Refused::TooManyPoints);
                }
                self.point = attribute(start, "name")?.unwrap_or_default();
                self.position = None;
                self.leg = Settings::default();
                Tag::Waypoint
            }
            (Some(Tag::Waypoint), "position") => {
                let number = |name: &str| -> Result<Option<f64>, Refused> {
                    Ok(attribute(start, name)?.and_then(|text| text.trim().parse().ok()))
                };
                let (latitude, longitude) = (number("lat")?, number("lon")?);
                // Out of range is refused here; `Position` would wrap a longitude.
                self.position = latitude.zip(longitude).and_then(|(latitude, longitude)| {
                    (f64::abs(longitude) <= 180.0)
                        .then(|| Position::from_degrees(latitude, longitude).ok())
                        .flatten()
                });
                Tag::Other
            }
            (Some(Tag::Waypoint), "leg") => {
                self.leg = self.settings(start)?;
                Tag::Other
            }
            (Some(Tag::Default), "leg") => {
                self.default = self.settings(start)?;
                Tag::Other
            }
            _ => Tag::Other,
        };
        self.open.push(tag);
        Ok(())
    }

    fn end(&mut self) -> Result<(), Refused> {
        match self.open.pop() {
            Some(Tag::Waypoint) => match self.position.take() {
                Some(position) => {
                    let name = std::mem::take(&mut self.point);
                    self.points
                        .push((position, name, std::mem::take(&mut self.leg)));
                }
                None => self.broken = Some("a waypoint has no position that can be read"),
            },
            Some(_) => {}
            None => return Err(bad("an element that was not opened is closed")),
        }
        Ok(())
    }

    fn document(self) -> Document {
        let mut document = Document {
            dropped: self.dropped,
            ..Document::default()
        };
        let name = if self.name.trim().is_empty() {
            UNNAMED.to_owned()
        } else {
            self.name
        };
        // The default is said before the legs, but where it stands in the file does not matter.
        let points = self
            .points
            .into_iter()
            .enumerate()
            .map(|(n, (position, point, leg))| RoutePoint {
                position,
                name: point,
                waypoint: None,
                leg: if n == 0 {
                    Leg::default()
                } else {
                    leg.leg(&self.default)
                },
                margins: None,
                extras: Extras::default(),
            })
            .collect();
        let route = Route {
            name,
            note: String::new(),
            points,
            extras: Extras::default(),
            profile: None,
        };
        let problem = self
            .broken
            .map(str::to_owned)
            .or_else(|| check_route(&route).err().map(|why| why.to_string()));
        match problem {
            Some(why) => document.skipped.push(format!("the route: {why}")),
            None => document.routes.push(Item {
                id: None,
                data: route,
            }),
        }
        document
    }
}

/// Reads an RTZ file: one route, or why it is not one.
///
/// # Errors
///
/// When nothing of the file can be taken.
pub fn read(bytes: &[u8]) -> Result<Document, Refused> {
    if bytes.len() > MAX_BYTES {
        return Err(Refused::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Refused::NotUtf8)?;
    let mut reader = NsReader::from_str(text.strip_prefix('\u{feff}').unwrap_or(text));
    let mut walk = Walk::default();
    loop {
        let (namespace, event) = reader.read_resolved_event().map_err(bad)?;
        let rtz = matches!(
            namespace,
            ResolveResult::Bound(Namespace(n))
                if n.strip_prefix(NAMESPACE).is_some_and(|v| VERSIONS.contains(&v))
        );
        match event {
            Event::Start(start) => walk.start(rtz, &start)?,
            Event::Empty(start) => {
                walk.start(rtz, &start)?;
                walk.end()?;
            }
            Event::End(_) => walk.end()?,
            Event::DocType(_) => return Err(Refused::DocumentType),
            Event::Eof => break,
            _ => {}
        }
    }
    if walk.roots == 0 || !walk.open.is_empty() {
        return Err(bad("the document ends before it is complete"));
    }
    Ok(walk.document())
}

/// A route as an RTZ 1.1 file.
#[must_use]
pub fn write(route: &Route) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<route version=\"1.1\" \
         xmlns=\"http://www.cirm.org/RTZ/1/1\">\n",
    );
    // Writing to a string cannot fail.
    let _ = writeln!(
        out,
        "  <routeInfo routeName=\"{}\"/>\n  <waypoints>",
        escape(&route.name)
    );
    for (n, point) in route.points.iter().enumerate() {
        let _ = write!(out, "    <waypoint id=\"{}\"", n + 1);
        if !point.name.is_empty() {
            let _ = write!(out, " name=\"{}\"", escape(&point.name));
        }
        let _ = writeln!(
            out,
            ">\n      <position lat=\"{:.7}\" lon=\"{:.7}\"/>",
            point.position.latitude_degrees(),
            // RTZ says 180 degrees west, not east.
            west_of_180(point.position.longitude_degrees()),
        );
        if n > 0 {
            let method = match point.leg.method {
                LegMethod::Rhumb => "Loxodrome",
                LegMethod::GreatCircle => "Orthodrome",
            };
            let _ = write!(out, "      <leg geometryType=\"{method}\"");
            if let Some(miles) = point.leg.cross_track_limit.map(|m| m / MILE)
                && miles < XTD_LIMIT
            {
                let _ = write!(
                    out,
                    " portsideXTD=\"{miles:.6}\" starboardXTD=\"{miles:.6}\""
                );
            }
            out.push_str("/>\n");
        }
        out.push_str("    </waypoint>\n");
    }
    out.push_str("  </waypoints>\n</route>\n");
    out
}

/// A longitude as RTZ takes one: from -180 up to, but not, 180.
fn west_of_180(longitude: f64) -> f64 {
    if longitude >= 179.999_999_95 {
        longitude - 360.0
    } else {
        longitude
    }
}

#[cfg(test)]
mod tests;
