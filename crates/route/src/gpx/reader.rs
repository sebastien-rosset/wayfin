//! Reading GPX: a walk over the events of the XML, with only the open elements held.

use geodesy::Position;
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};
use quick_xml::reader::NsReader;

use super::{
    Document, Item, MAX_BYTES, MAX_FILE_POINTS, MAX_FILE_TRACKS, NAMESPACE, Refused, time,
};
use crate::extras;
use crate::library::{MAX_POINTS, check_route, check_track, check_waypoint};
use crate::margins::{set_named, warning};
use engine_api::{
    Extras, Id, Leg, LegMargins, LegMethod, Link, LoggedPoint, MAX_FINDINGS, Route, RoutePoint,
    Track, Waypoint,
};

/// The most elements inside one another.
const MAX_DEPTH: usize = 64;
/// The longest start tag, in bytes: its attributes are compared with one another.
const MAX_TAG: usize = 65_536;
/// The most reasons that are listed for what was left out.
const MAX_SKIPPED: usize = 1000;

/// What an open element is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Tag {
    Gpx,
    Wpt,
    Rte,
    Rtept,
    Trk,
    Trkseg,
    Trkpt,
    Extensions,
    Name,
    Desc,
    Cmt,
    Ele,
    Time,
    Sym,
    Type,
    Link,
    LinkText,
    LinkType,
    Url,
    UrlName,
    OwnId,
    OwnProfile,
    OwnWaypoint,
    Margins,
    /// An element of which only the content is not wanted.
    Other,
}

impl Tag {
    /// Whether the text inside is kept.
    fn holds_text(self) -> bool {
        matches!(
            self,
            Self::Name
                | Self::Desc
                | Self::Cmt
                | Self::Ele
                | Self::Time
                | Self::Sym
                | Self::Type
                | Self::LinkText
                | Self::LinkType
                | Self::Url
                | Self::UrlName
                | Self::OwnId
                | Self::OwnProfile
                | Self::OwnWaypoint
        )
    }
}

/// The waypoint, route or route point that is being read.
#[derive(Debug, Default)]
struct Fields {
    position: Option<Position>,
    name: String,
    desc: Option<String>,
    cmt: Option<String>,
    id: Option<Id>,
    waypoint: Option<Id>,
    profile: Option<String>,
    leg: Leg,
    margins: Option<LegMargins>,
    extras: Extras,
    url: String,
    url_name: String,
    /// Fields kept for other tools that could not be read.
    unread: usize,
}

impl Fields {
    /// The extras, without what may not be saved, which is counted in `dropped`.
    fn extras(&mut self, dropped: &mut usize) -> Extras {
        let mut extras = std::mem::take(&mut self.extras);
        let href = std::mem::take(&mut self.url);
        if !href.is_empty() {
            extras.links.push(Link {
                href,
                text: std::mem::take(&mut self.url_name),
                kind: String::new(),
            });
        }
        *dropped += self.unread + extras::keep(&mut extras);
        extras
    }
}

#[derive(Debug, Default)]
struct Walk {
    open: Vec<Tag>,
    text: String,
    waypoint: Fields,
    route: Fields,
    point: Fields,
    points: Vec<RoutePoint>,
    track: Fields,
    segments: Vec<Vec<LoggedPoint>>,
    segment: Vec<LoggedPoint>,
    /// The point of a track that is being read.
    logged: Fields,
    tracks_seen: usize,
    /// Whether a point of the track being read was left out.
    holes: bool,
    /// Why the route being read cannot be taken.
    broken: Option<&'static str>,
    waypoints_seen: usize,
    routes_seen: usize,
    points_seen: usize,
    warnings_seen: usize,
    roots: usize,
    document: Document,
}

fn bad(why: impl ToString) -> Refused {
    Refused::NotGpx(why.to_string())
}

/// Whether XML may hold the character.
fn allowed(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}'))
}

/// The position of an element, when both of its attributes are there and in range.
fn position(latitude: Option<&str>, longitude: Option<&str>) -> Option<Position> {
    let latitude: f64 = latitude?.trim().parse().ok()?;
    let longitude: f64 = longitude?.trim().parse().ok()?;
    // Out of range is refused here; `Position` would wrap a longitude.
    (longitude.abs() <= 180.0)
        .then(|| Position::from_degrees(latitude, longitude).ok())
        .flatten()
}

/// The settings of a leg from the attributes of its element, unless one of them cannot be read.
fn settings(method: Option<&str>, radius: Option<&str>, limit: Option<&str>) -> Option<Leg> {
    let metres = |text: Option<&str>| match text {
        Some(text) => text.parse::<f64>().ok().map(Some),
        None => Some(None),
    };
    Some(Leg {
        method: match method {
            None | Some("rhumb") => LegMethod::Rhumb,
            Some("great-circle") => LegMethod::GreatCircle,
            Some(_) => return None,
        },
        arrival_radius: metres(radius)?,
        cross_track_limit: metres(limit)?,
    })
}

/// The values of the named attributes; an error for a malformed or repeated one.
fn attributes<const N: usize>(
    start: &BytesStart<'_>,
    names: [&str; N],
) -> Result<[Option<String>; N], Refused> {
    let mut found = [const { None }; N];
    for attribute in start.attributes() {
        let attribute = attribute.map_err(bad)?;
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(bad)?;
        for (name, slot) in names.iter().zip(&mut found) {
            if attribute.key.as_ref() == *name {
                *slot = Some(value.to_string());
            }
        }
    }
    Ok(found)
}

impl Walk {
    fn counted(&mut self) -> Result<(), Refused> {
        self.points_seen += 1;
        if self.points_seen > MAX_FILE_POINTS {
            return Err(Refused::TooManyPoints);
        }
        Ok(())
    }

    fn skip(&mut self, why: String) {
        let listed = self.document.skipped.len();
        if listed < MAX_SKIPPED {
            self.document.skipped.push(why);
        } else if listed == MAX_SKIPPED {
            self.document.skipped.push("and more".to_owned());
        }
    }

    fn start(&mut self, own: bool, start: &BytesStart<'_>) -> Result<(), Refused> {
        let local = start.local_name();
        let local = local.as_ref();
        if start.len() > MAX_TAG {
            return Err(bad("a tag that is too long"));
        }
        if self.open.len() >= MAX_DEPTH {
            return Err(bad("elements nested too deeply"));
        }
        let parent = self.open.last().copied();
        // Attributes are looked at on every element, so that a malformed one is refused.
        let [lat, lon, method, radius, limit, href] = attributes(
            start,
            [
                "lat",
                "lon",
                "method",
                "arrivalRadius",
                "crossTrackLimit",
                "href",
            ],
        )?;
        let tag = match (parent, local) {
            (None, "gpx") => {
                self.roots += 1;
                if self.roots > 1 {
                    return Err(bad("more than one root"));
                }
                Tag::Gpx
            }
            (None, _) => return Err(bad("the root is not gpx")),
            (Some(Tag::Gpx), "wpt") => {
                self.counted()?;
                self.waypoints_seen += 1;
                self.waypoint = Fields {
                    position: position(lat.as_deref(), lon.as_deref()),
                    ..Fields::default()
                };
                Tag::Wpt
            }
            (Some(Tag::Gpx), "rte") => {
                self.routes_seen += 1;
                self.route = Fields::default();
                self.points.clear();
                self.broken = None;
                self.warnings_seen = 0;
                Tag::Rte
            }
            (Some(Tag::Rte), "rtept") => {
                self.counted()?;
                self.point = Fields {
                    position: position(lat.as_deref(), lon.as_deref()),
                    ..Fields::default()
                };
                Tag::Rtept
            }
            (Some(Tag::Gpx), "trk") => {
                self.tracks_seen += 1;
                if self.tracks_seen > MAX_FILE_TRACKS {
                    return Err(Refused::TooManyTracks);
                }
                self.track = Fields::default();
                self.segments.clear();
                self.segment.clear();
                self.holes = false;
                Tag::Trk
            }
            (Some(Tag::Trk), "trkseg") => Tag::Trkseg,
            (Some(Tag::Trkseg), "trkpt") => {
                self.logged = Fields {
                    position: position(lat.as_deref(), lon.as_deref()),
                    ..Fields::default()
                };
                Tag::Trkpt
            }
            (Some(Tag::Trk), "name") => Tag::Name,
            (Some(Tag::Trk), "extensions") => Tag::Extensions,
            (Some(Tag::Trkpt), "time") => Tag::Time,
            (Some(Tag::Wpt | Tag::Rte), "name") | (Some(Tag::Rtept), "name") => Tag::Name,
            (Some(Tag::Wpt | Tag::Rte | Tag::Rtept), "desc") => Tag::Desc,
            (Some(Tag::Wpt | Tag::Rte | Tag::Rtept), "cmt") => Tag::Cmt,
            (Some(Tag::Wpt | Tag::Rtept), "ele") => Tag::Ele,
            (Some(Tag::Wpt | Tag::Rtept), "time") => Tag::Time,
            (Some(Tag::Wpt | Tag::Rtept), "sym") => Tag::Sym,
            (Some(Tag::Wpt | Tag::Rte | Tag::Rtept), "type") => Tag::Type,
            (Some(Tag::Wpt | Tag::Rte | Tag::Rtept), "link") => {
                // One that cannot be kept is not held at all: a file may have millions.
                let href = href.unwrap_or_default();
                if self.fields().extras.links.len() < extras::MAX_LINKS
                    && extras::address_fits(&href)
                {
                    self.fields().extras.links.push(Link {
                        href,
                        ..Link::default()
                    });
                    Tag::Link
                } else {
                    self.document.dropped += 1;
                    Tag::Other
                }
            }
            // GPX 1.0 has one link, as two elements.
            (Some(Tag::Wpt | Tag::Rte | Tag::Rtept), "url") => Tag::Url,
            (Some(Tag::Wpt | Tag::Rte | Tag::Rtept), "urlname") => Tag::UrlName,
            (Some(Tag::Link), "text") => Tag::LinkText,
            (Some(Tag::Link), "type") => Tag::LinkType,
            (Some(Tag::Wpt | Tag::Rte | Tag::Rtept), "extensions") => Tag::Extensions,
            (Some(Tag::Extensions), "id") if own && !self.in_point() => Tag::OwnId,
            (Some(Tag::Extensions), "profile") if own && !self.in_point() => Tag::OwnProfile,
            (Some(Tag::Extensions), "waypoint") if own && self.in_point() => Tag::OwnWaypoint,
            (Some(Tag::Extensions), "leg") if own && self.in_point() => {
                match settings(method.as_deref(), radius.as_deref(), limit.as_deref()) {
                    Some(leg) => self.point.leg = leg,
                    None => self.broken = Some("a leg setting cannot be read"),
                }
                Tag::Other
            }
            (Some(Tag::Extensions), "margins") if own && self.in_point() => {
                let [set] = attributes(start, ["set"])?;
                match set.as_deref().and_then(set_named) {
                    Some(set) => {
                        self.point.margins = Some(LegMargins {
                            set,
                            warnings: Vec::new(),
                        });
                        Tag::Margins
                    }
                    None => {
                        self.broken = Some("a leg's margins cannot be read");
                        Tag::Other
                    }
                }
            }
            (Some(Tag::Margins), "warning") if own => {
                let [kind, value, distance] = attributes(start, ["kind", "value", "distance"])?;
                let found = kind.zip(lat).zip(lon).zip(distance).and_then(
                    |(((kind, lat), lon), distance)| {
                        warning(&kind, value.as_deref(), &lat, &lon, &distance)
                    },
                );
                self.warnings_seen += 1;
                match (found, &mut self.point.margins) {
                    (Some(found), Some(margins)) if self.warnings_seen <= MAX_FINDINGS => {
                        margins.warnings.push(found);
                    }
                    _ => self.broken = Some("a leg's warnings cannot be read"),
                }
                Tag::Other
            }
            (
                Some(
                    Tag::Gpx
                    | Tag::Wpt
                    | Tag::Rte
                    | Tag::Rtept
                    | Tag::Trk
                    | Tag::Trkseg
                    | Tag::Extensions,
                ),
                _,
            ) => {
                self.document.dropped += 1;
                Tag::Other
            }
            // Among them what a file says of each fix: not kept, and counting it would say nothing.
            _ => Tag::Other,
        };
        if tag.holds_text() {
            self.text.clear();
        }
        self.open.push(tag);
        Ok(())
    }

    fn in_point(&self) -> bool {
        self.open.contains(&Tag::Rtept)
    }

    fn text(&mut self, text: &str) -> Result<(), Refused> {
        if !text.chars().all(allowed) {
            return Err(bad("a character that XML does not allow"));
        }
        match self.open.last() {
            Some(tag) if tag.holds_text() => self.text.push_str(text),
            None if !text.trim_start_matches('\u{feff}').trim().is_empty() => {
                return Err(bad("text outside the root"));
            }
            _ => {}
        }
        Ok(())
    }

    /// The element that the fields of the innermost thing belong to.
    fn fields(&mut self) -> &mut Fields {
        if self.open.contains(&Tag::Trkpt) {
            &mut self.logged
        } else if self.open.contains(&Tag::Trk) {
            &mut self.track
        } else if self.open.contains(&Tag::Rtept) {
            &mut self.point
        } else if self.open.contains(&Tag::Rte) {
            &mut self.route
        } else {
            &mut self.waypoint
        }
    }

    fn end(&mut self) -> Result<(), Refused> {
        let Some(tag) = self.open.pop() else {
            return Err(bad("an end with no start"));
        };
        let text = std::mem::take(&mut self.text);
        match tag {
            Tag::Name => self.fields().name = text,
            Tag::Desc => self.fields().desc = Some(text),
            Tag::Cmt => self.fields().cmt = Some(text),
            Tag::Ele => match text.trim().parse() {
                Ok(metres) => self.fields().extras.elevation = Some(metres),
                Err(_) => self.fields().unread += 1,
            },
            Tag::Time => match time::millis(&text) {
                Some(at) => self.fields().extras.time = Some(at),
                None => self.fields().unread += 1,
            },
            Tag::Sym => self.fields().extras.symbol = text,
            Tag::Type => self.fields().extras.kind = text,
            Tag::LinkText => {
                if let Some(link) = self.fields().extras.links.last_mut() {
                    link.text = text;
                }
            }
            Tag::LinkType => {
                if let Some(link) = self.fields().extras.links.last_mut() {
                    link.kind = text;
                }
            }
            Tag::Url => self.fields().url = text,
            Tag::UrlName => self.fields().url_name = text,
            Tag::OwnId => self.fields().id = Id::parse(text.trim()),
            Tag::OwnProfile => self.fields().profile = Some(text.trim().to_owned()),
            Tag::OwnWaypoint => self.point.waypoint = Id::parse(text.trim()),
            Tag::Wpt => self.take_waypoint(),
            Tag::Rtept => self.take_point(),
            Tag::Rte => self.take_route(),
            Tag::Trkpt => self.take_logged()?,
            Tag::Trkseg => self.end_segment(),
            Tag::Trk => self.take_track(),
            _ => self.text = text,
        }
        Ok(())
    }

    fn take_waypoint(&mut self) {
        let mut fields = std::mem::take(&mut self.waypoint);
        let number = self.waypoints_seen;
        let Some(position) = fields.position else {
            self.skip(format!("waypoint {number}: no usable position"));
            return;
        };
        let mut extras = fields.extras(&mut self.document.dropped);
        // The comment stands for the note only where there is no description.
        let cmt = fields.cmt.unwrap_or_default();
        let note = match fields.desc {
            Some(desc) => {
                extras.comment = cmt;
                self.document.dropped += extras::keep(&mut extras);
                desc
            }
            None => cmt,
        };
        let data = Waypoint {
            name: named(fields.name, "Waypoint", number),
            position,
            note,
            extras,
        };
        match check_waypoint(&data) {
            Ok(()) => self.document.waypoints.push(Item {
                id: fields.id,
                data,
            }),
            Err(invalid) => self.skip(format!("waypoint {number}: {invalid}")),
        }
    }

    fn take_point(&mut self) {
        let mut fields = std::mem::take(&mut self.point);
        let Some(position) = fields.position else {
            self.broken = Some("a point has no usable position");
            return;
        };
        if self.points.len() >= MAX_POINTS {
            self.broken = Some("more than 10000 points");
            return;
        }
        let leg = if self.points.is_empty() {
            Leg::default()
        } else {
            fields.leg
        };
        let margins = fields.margins.take().filter(|_| !self.points.is_empty());
        let mut extras = fields.extras(&mut self.document.dropped);
        extras.comment = fields.cmt.unwrap_or_default();
        extras.note = fields.desc.unwrap_or_default();
        self.document.dropped += extras::keep(&mut extras);
        self.points.push(RoutePoint {
            position,
            name: fields.name,
            waypoint: fields.waypoint,
            leg,
            margins,
            extras,
        });
    }

    fn take_logged(&mut self) -> Result<(), Refused> {
        let fields = std::mem::take(&mut self.logged);
        self.document.dropped += fields.unread;
        let Some(position) = fields.position else {
            // Nothing is drawn across what is not known.
            self.holes = true;
            self.end_segment();
            return Ok(());
        };
        self.segment.push(LoggedPoint {
            position,
            time: fields.extras.time,
        });
        Ok(())
    }

    fn end_segment(&mut self) {
        if !self.segment.is_empty() {
            self.segments.push(std::mem::take(&mut self.segment));
        }
    }

    fn take_track(&mut self) {
        let fields = std::mem::take(&mut self.track);
        let number = self.tracks_seen;
        if self.holes {
            self.skip(format!("track {number}: points with no usable position"));
        }
        let data = Track {
            name: named(fields.name, "Track", number),
            segments: std::mem::take(&mut self.segments),
        };
        if data.segments.is_empty() {
            self.skip(format!("track {number}: no point"));
            return;
        }
        match check_track(&data) {
            Ok(()) => self.document.tracks.push(Item {
                id: fields.id,
                data,
            }),
            Err(invalid) => self.skip(format!("track {number}: {invalid}")),
        }
    }

    fn take_route(&mut self) {
        let mut fields = std::mem::take(&mut self.route);
        let number = self.routes_seen;
        let mut extras = fields.extras(&mut self.document.dropped);
        extras.comment = fields.cmt.take().unwrap_or_default();
        self.document.dropped += extras::keep(&mut extras);
        let data = Route {
            profile: fields.profile,
            name: named(fields.name, "Route", number),
            note: fields.desc.unwrap_or_default(),
            points: std::mem::take(&mut self.points),
            extras,
        };
        let checked = match self.broken.take() {
            Some(why) => Err(why.to_owned()),
            None => check_route(&data).map_err(|invalid| invalid.to_string()),
        };
        match checked {
            Ok(()) => self.document.routes.push(Item {
                id: fields.id,
                data,
            }),
            Err(why) => self.skip(format!("route {number}: {why}")),
        }
    }
}

fn named(name: String, kind: &str, number: usize) -> String {
    if name.trim().is_empty() {
        format!("{kind} {number}")
    } else {
        name
    }
}

/// Reads a GPX file.
///
/// # Errors
///
/// When nothing of it can be taken.
pub fn read(bytes: &[u8]) -> Result<Document, Refused> {
    if bytes.len() > MAX_BYTES {
        return Err(Refused::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Refused::NotUtf8)?;
    let mut reader = NsReader::from_str(text.strip_prefix('\u{feff}').unwrap_or(text));
    let mut walk = Walk::default();
    loop {
        let (namespace, event) = reader.read_resolved_event().map_err(bad)?;
        let own = matches!(namespace, ResolveResult::Bound(Namespace(n)) if n == NAMESPACE);
        match event {
            Event::Start(start) => walk.start(own, &start)?,
            Event::Empty(start) => {
                walk.start(own, &start)?;
                walk.end()?;
            }
            Event::End(_) => walk.end()?,
            Event::Text(text) => walk.text(&text.xml_content(XmlVersion::Implicit1_0))?,
            Event::CData(text) => walk.text(&text.xml_content(XmlVersion::Implicit1_0))?,
            Event::GeneralRef(reference) => {
                let character = match reference.resolve_char_ref().map_err(bad)? {
                    Some(character) => character.to_string(),
                    None => {
                        let name = reference.xml_content(XmlVersion::Implicit1_0);
                        quick_xml::escape::resolve_predefined_entity(&name)
                            .ok_or_else(|| bad("an entity that is not defined"))?
                            .to_owned()
                    }
                };
                if walk.open.is_empty() {
                    return Err(bad("text outside the root"));
                }
                walk.text(&character)?;
            }
            Event::DocType(_) => return Err(Refused::DocumentType),
            Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
            Event::Eof => break,
        }
    }
    if walk.roots == 0 || !walk.open.is_empty() {
        return Err(bad("the document ends before it is complete"));
    }
    Ok(walk.document)
}
