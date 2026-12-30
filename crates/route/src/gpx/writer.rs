//! The GPX 1.1 that the library writes.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use geodesy::Position;

use super::point_values::GARMIN;
use super::{Item, NAMESPACE, PointFix};
use engine_api::{Extras, Leg, LegMargins, LegMethod, Link, Route, Track, Waypoint, utc_text};

use crate::margins::{kind_name, set_name};

/// Text as the content of an element. A carriage return is written as a reference, or a reader
/// would take it for a line end.
pub(super) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            c => out.push(c),
        }
    }
    out
}

fn element(out: &mut String, name: &str, text: &str) {
    if !text.is_empty() {
        let _ = write!(out, "<{name}>{}</{name}>", escaped(text));
    }
}

/// Opens an element at a position. GPX has longitudes from -180 up to, not including, 180.
pub(super) fn open(out: &mut String, name: &str, position: Position) {
    let mut longitude = position.longitude_degrees();
    if longitude >= 180.0 {
        longitude -= 360.0;
    }
    let _ = write!(
        out,
        r#"<{name} lat="{}" lon="{longitude}">"#,
        position.latitude_degrees()
    );
}

/// Text as the value of an attribute in double quotes.
fn quoted(text: &str) -> String {
    escaped(text).replace('"', "&quot;")
}

fn links(out: &mut String, links: &[Link]) {
    for link in links {
        let _ = write!(out, r#"<link href="{}">"#, quoted(&link.href));
        element(out, "text", &link.text);
        element(out, "type", &link.kind);
        out.push_str("</link>");
    }
}

/// What stands before the name of a point.
fn before_name(out: &mut String, extras: &Extras) {
    if let Some(metres) = extras.elevation {
        let _ = write!(out, "<ele>{metres}</ele>");
    }
    if let Some(time) = extras.time {
        element(out, "time", &utc_text(time));
    }
}

fn extensions(out: &mut String, inside: &str) {
    if !inside.is_empty() {
        let _ = write!(out, "<extensions>{inside}</extensions>");
    }
}

fn leg(leg: Leg) -> String {
    if leg == Leg::default() {
        return String::new();
    }
    let mut out = "<x:leg".to_owned();
    if leg.method == LegMethod::GreatCircle {
        out.push_str(r#" method="great-circle""#);
    }
    if let Some(metres) = leg.arrival_radius {
        let _ = write!(out, r#" arrivalRadius="{metres}""#);
    }
    if let Some(metres) = leg.cross_track_limit {
        let _ = write!(out, r#" crossTrackLimit="{metres}""#);
    }
    out.push_str("/>");
    out
}

fn margins(margins: Option<&LegMargins>) -> String {
    let Some(margins) = margins else {
        return String::new();
    };
    let mut out = format!(r#"<x:margins set="{}">"#, set_name(margins.set));
    for found in &margins.warnings {
        let Some((kind, value)) = kind_name(&found.kind) else {
            continue;
        };
        let value = value
            .map(|value| format!(r#" value="{value}""#))
            .unwrap_or_default();
        let _ = write!(
            out,
            r#"<x:warning kind="{kind}"{value} lat="{}" lon="{}" distance="{}"/>"#,
            found.position.latitude_degrees(),
            found.position.longitude_degrees(),
            found.distance.metres()
        );
    }
    out.push_str("</x:margins>");
    out
}

/// The GPX 1.1 document of these.
pub fn write(waypoints: &[Item<Waypoint>], routes: &[Item<Route>]) -> String {
    let mut out = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            "\n",
            r#"<gpx version="1.1" creator="engine" xmlns="http://www.topografix.com/GPX/1/1" xmlns:x="{}" xmlns:gpxtpx="{}">"#,
            "\n"
        ),
        NAMESPACE, GARMIN
    );
    let own_id = |id: &Option<engine_api::Id>| {
        id.as_ref()
            .map(|id| format!("<x:id>{id}</x:id>"))
            .unwrap_or_default()
    };
    for item in waypoints {
        open(&mut out, "wpt", item.data.position);
        let extras = &item.data.extras;
        before_name(&mut out, extras);
        element(&mut out, "name", &item.data.name);
        element(&mut out, "cmt", &extras.comment);
        // With no description a comment would be read as the note.
        if item.data.note.is_empty() && !extras.comment.is_empty() {
            out.push_str("<desc></desc>");
        }
        element(&mut out, "desc", &item.data.note);
        links(&mut out, &extras.links);
        element(&mut out, "sym", &extras.symbol);
        element(&mut out, "type", &extras.kind);
        extensions(&mut out, &own_id(&item.id));
        out.push_str("</wpt>\n");
    }
    for item in routes {
        out.push_str("<rte>");
        element(&mut out, "name", &item.data.name);
        element(&mut out, "cmt", &item.data.extras.comment);
        element(&mut out, "desc", &item.data.note);
        links(&mut out, &item.data.extras.links);
        element(&mut out, "type", &item.data.extras.kind);
        let mut inside = own_id(&item.id);
        if let Some(profile) = &item.data.profile {
            let _ = write!(inside, "<x:profile>{}</x:profile>", escaped(profile));
        }
        extensions(&mut out, &inside);
        out.push('\n');
        for point in &item.data.points {
            open(&mut out, "rtept", point.position);
            before_name(&mut out, &point.extras);
            element(&mut out, "name", &point.name);
            element(&mut out, "cmt", &point.extras.comment);
            element(&mut out, "desc", &point.extras.note);
            links(&mut out, &point.extras.links);
            element(&mut out, "sym", &point.extras.symbol);
            element(&mut out, "type", &point.extras.kind);
            let mut inside = String::new();
            if let Some(waypoint) = &point.waypoint {
                let _ = write!(inside, "<x:waypoint>{waypoint}</x:waypoint>");
            }
            inside.push_str(&leg(point.leg));
            inside.push_str(&margins(point.margins.as_ref()));
            extensions(&mut out, &inside);
            out.push_str("</rtept>\n");
        }
        out.push_str("</rte>\n");
    }
    out.push_str("</gpx>\n");
    out
}

/// A document that [`write`] made, with these tracks after what it holds (SPEC-0166): a `trk` each,
/// with a `trkseg` for each segment. Beside each track is what is known of its positions, by the
/// time of the point (SPEC-0179).
pub fn with_tracks(
    mut document: String,
    tracks: &[(Item<Track>, BTreeMap<i64, PointFix>)],
) -> String {
    if tracks.is_empty() {
        return document;
    }
    const END: &str = "</gpx>";
    let at = document.rfind(END).unwrap_or(document.len());
    document.truncate(at);
    for (track, fixes) in tracks {
        let _ = write!(document, "<trk><name>{}</name>", escaped(&track.data.name));
        if let Some(id) = &track.id {
            extensions(&mut document, &format!("<x:id>{id}</x:id>"));
        }
        document.push('\n');
        for segment in &track.data.segments {
            document.push_str("<trkseg>\n");
            for point in segment {
                open(&mut document, "trkpt", point.position);
                let fix = point.time.and_then(|time| fixes.get(&time));
                fix.copied()
                    .unwrap_or_default()
                    .write(point.time.map(utc_text).as_deref(), &mut document);
                document.push_str("</trkpt>\n");
            }
            document.push_str("</trkseg>\n");
        }
        document.push_str("</trk>\n");
    }
    document.push_str(END);
    document.push('\n');
    document
}
