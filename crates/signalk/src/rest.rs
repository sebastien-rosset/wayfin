//! The answers over HTTP: discovery, the document of the values, the course and the resources.

use engine_api::{Id, LibraryError, LibraryRead, Route, Saved, View, Waypoint, utc_text};
use serde_json::{Map, Value as Json, json};

use crate::http::Request;
use crate::model::{self, VERSION};
use crate::options::{Options, uuid};

/// The status and the body that answer a request.
pub(crate) fn respond(
    request: &Request,
    view: &View,
    options: &Options,
    library: &impl LibraryRead,
) -> (u16, String) {
    if request.method != "GET" {
        return error(405, "nothing can be changed here");
    }
    let segments: Vec<&str> = request.path.split('/').filter(|s| !s.is_empty()).collect();
    let found = match segments.as_slice() {
        ["signalk"] => Some(discovery(request.host.as_deref().unwrap_or_default())),
        ["signalk", "v1", "api", rest @ ..] => {
            let items = model::items(view, options);
            let mut node = &model::document(&items, &options.self_context());
            let own = options.self_context();
            let own = own.strip_prefix("vessels.").unwrap_or_default();
            let mut found = true;
            for (index, segment) in rest.iter().enumerate() {
                let segment = match (index, rest.first(), *segment) {
                    (1, Some(&"vessels"), "self") => own,
                    _ => segment,
                };
                match node.get(segment) {
                    Some(below) => node = below,
                    None => found = false,
                }
            }
            found.then(|| node.clone())
        }
        ["signalk", "v2", "api", "resources", kind] => match resources(kind, library) {
            Ok(found) => found,
            Err(why) => return error(500, &why.to_string()),
        },
        ["signalk", "v2", "api", "resources", kind, id] => match resource(kind, id, library) {
            Ok(found) => found,
            Err(why) => return error(500, &why.to_string()),
        },
        [
            "signalk",
            "v2",
            "api",
            "vessels",
            "self",
            "navigation",
            "course",
            rest @ ..,
        ] if options.course => {
            let course = course(view, options);
            match rest {
                [] => Some(course),
                ["calcValues"] => course.get("calcValues").cloned(),
                _ => None,
            }
        }
        _ => None,
    };
    match found {
        Some(found) => (200, found.to_string()),
        None => error(404, "not found"),
    }
}

fn error(status: u16, message: &str) -> (u16, String) {
    (
        status,
        json!({ "state": "COMPLETED", "statusCode": status, "message": message }).to_string(),
    )
}

fn discovery(host: &str) -> Json {
    json!({
        "endpoints": {
            "v1": {
                "version": VERSION,
                "signalk-http": format!("http://{host}/signalk/v1/api/"),
                "signalk-ws": format!("ws://{host}/signalk/v1/stream"),
            },
            "v2": {
                "version": "2.0.0",
                "signalk-http": format!("http://{host}/signalk/v2/api/"),
            },
        },
        "server": { "id": "engine", "version": engine_api::API_VERSION },
    })
}

/// The course as one object; empty when none is active.
fn course(view: &View, options: &Options) -> Json {
    let mut options = options.clone();
    options.relay.clear();
    let mut course = Map::new();
    let mut calc = Map::new();
    for item in model::items(view, &options) {
        let Some(path) = item.path.strip_prefix("navigation.course.") else {
            continue;
        };
        match path.strip_prefix("calcValues.") {
            Some(name) => calc.insert(name.to_owned(), item.value),
            None => course.insert(path.to_owned(), item.value),
        };
    }
    if !calc.is_empty() {
        course.insert("calcValues".to_owned(), Json::Object(calc));
    }
    if let Some(millis) = view.date().millis {
        course.insert("timestamp".to_owned(), utc_text(millis).into());
    }
    Json::Object(course)
}

fn resources(kind: &str, library: &impl LibraryRead) -> Result<Option<Json>, LibraryError> {
    let mut all = Map::new();
    match kind {
        "routes" => {
            for summary in library.routes()? {
                let saved = library.route(&summary.id)?;
                all.insert(uuid(summary.id.as_str()), route(&saved, summary.length));
            }
        }
        "waypoints" => {
            for saved in library.waypoints()? {
                all.insert(uuid(saved.id.as_str()), waypoint(&saved));
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(Json::Object(all)))
}

fn resource(
    kind: &str,
    id: &str,
    library: &impl LibraryRead,
) -> Result<Option<Json>, LibraryError> {
    let Some(id) = Id::parse(&id.replace('-', "")) else {
        return Ok(None);
    };
    let found = match kind {
        "routes" => library
            .routes()?
            .into_iter()
            .find(|summary| summary.id == id)
            .map(|summary| Ok::<_, LibraryError>(route(&library.route(&id)?, summary.length)))
            .transpose()?,
        "waypoints" => match library.waypoint(&id) {
            Ok(saved) => Some(waypoint(&saved)),
            Err(LibraryError::NotFound(_)) => None,
            Err(error) => return Err(error),
        },
        _ => None,
    };
    Ok(found)
}

/// A position as GeoJSON has it: longitude first.
fn coordinates(position: engine_api::Position) -> Json {
    json!([position.longitude_degrees(), position.latitude_degrees()])
}

fn route(saved: &Saved<Route>, length: f64) -> Json {
    let data = &saved.data;
    let line: Vec<Json> = data
        .points
        .iter()
        .map(|point| coordinates(point.position))
        .collect();
    let names: Vec<Json> = data
        .points
        .iter()
        .map(|point| json!({ "name": point.name }))
        .collect();
    json!({
        "name": data.name,
        "description": data.note,
        "distance": length,
        "feature": {
            "type": "Feature",
            "geometry": { "type": "LineString", "coordinates": line },
            "properties": { "coordinatesMeta": names },
        },
    })
}

fn waypoint(saved: &Saved<Waypoint>) -> Json {
    json!({
        "name": saved.data.name,
        "description": saved.data.note,
        "feature": {
            "type": "Feature",
            "geometry": { "type": "Point", "coordinates": coordinates(saved.data.position) },
            "properties": {},
        },
    })
}
