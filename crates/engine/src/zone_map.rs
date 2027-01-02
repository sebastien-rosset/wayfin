//! The time zones as a map, the next change of a clock and the changes along a route
//! (SPEC-0317), as the engine API has them.

use engine_api::{Area, Position, ZoneChange, ZoneCrossing, ZoneLabel, ZoneMap, ZoneMapError};
use timezones::{Bounds, MapError, ZoneFile};

fn refused(why: MapError) -> ZoneMapError {
    ZoneMapError::BadRequest(why.to_string())
}

/// The time zones of an area at an instant.
pub(crate) fn map(file: &ZoneFile, area: &Area, at: i64) -> Result<ZoneMap, ZoneMapError> {
    let bounds = Bounds {
        south: area.south,
        north: area.north,
        west: area.west,
        east: area.east,
    };
    let found = file.map(&bounds, at.div_euclid(1000)).map_err(refused)?;
    Ok(answered(file, found))
}

/// The time zones of a turned rectangle at an instant.
pub(crate) fn map_within(
    file: &ZoneFile,
    corners: &[Position; 4],
    at: i64,
) -> Result<ZoneMap, ZoneMapError> {
    let found = file
        .map_within(corners, at.div_euclid(1000))
        .map_err(refused)?;
    Ok(answered(file, found))
}

fn answered(file: &ZoneFile, found: timezones::Map) -> ZoneMap {
    ZoneMap {
        lines: found.lines,
        sea: found.sea,
        labels: found
            .labels
            .into_iter()
            .map(|label| ZoneLabel {
                at: label.at,
                zone: label.zone,
                offset: label.offset,
                sea: label.sea,
            })
            .collect(),
        credit: file.attribution().to_owned(),
    }
}

/// The next change of the offset at a place after an instant.
pub(crate) fn next_change(file: &ZoneFile, position: Position, at: i64) -> Option<ZoneChange> {
    let zone = file.zone_at(position);
    let seconds = at.div_euclid(1000);
    let before = file.offset(zone, seconds)?;
    let (time, after) = file.next_change(zone, seconds)?;
    Some(ZoneChange {
        time: time.saturating_mul(1000),
        before,
        after,
    })
}

/// Where a route sailed at `speed` enters a country's waters with another offset.
pub(crate) fn crossings(
    file: &ZoneFile,
    route: &[Position],
    departure: i64,
    speed: f64,
) -> Result<Vec<ZoneCrossing>, ZoneMapError> {
    let found = file.crossings(route, departure, speed).map_err(refused)?;
    Ok(found
        .into_iter()
        .map(|crossing| ZoneCrossing {
            at: crossing.at,
            time: crossing.time,
            zone: crossing.zone,
            before: crossing.before,
            after: crossing.after,
        })
        .collect())
}
