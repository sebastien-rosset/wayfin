//! `world-map`: what the coarse map holds of an area (SPEC-0286).

use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::Path;

use engine_api::{Area, WorldMapRead as _};

/// The arguments after `world-map`: an area, and `--level N`.
pub fn request(rest: &[OsString]) -> Option<(Area, u8)> {
    let words: Vec<_> = rest.iter().map(|word| word.to_str()).collect();
    let (edges, level) = match words.as_slice() {
        [edges @ .., Some("--level"), Some(level)] => (edges, level.parse().ok()?),
        edges => (edges, 0),
    };
    Some((crate::job::area(edges)?, level))
}

/// Says what there is, its credit and the names.
pub fn run(data: &Path, area: &Area, level: u8) -> Result<(), String> {
    let map = engine::world_map(data, None)
        .world_map(area, level)
        .map_err(|error| error.to_string())?
        .ok_or("no world map is installed: job add world-map, then job run")?;
    let mut out = io::stdout().lock();
    let written = writeln!(
        out,
        "made {}, level {level}: {} land rings, {} lake rings, {} names\n{}",
        map.made,
        map.land.len(),
        map.lakes.len(),
        map.names.len(),
        map.credit.replace(char::is_control, " "),
    )
    .and_then(|()| {
        map.names.iter().try_for_each(|place| {
            writeln!(
                out,
                "{:.4} {:.4} {}",
                place.position.latitude_degrees(),
                place.position.longitude_degrees(),
                place.name.replace(char::is_control, " ")
            )
        })
    });
    written.map_err(|error| format!("cannot write: {error}"))
}
