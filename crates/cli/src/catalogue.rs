//! `catalogue`: what NOAA publishes, and what of it is installed (SPEC-0285).

use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::Path;

use engine_api::{Area, ChartRead as _, Installation};

/// The arguments after `catalogue`: none, or an area.
pub fn request(rest: &[OsString]) -> Option<Option<Area>> {
    if rest.is_empty() {
        return Some(None);
    }
    let edges: Vec<_> = rest.iter().map(|edge| edge.to_str()).collect();
    crate::job::area(&edges).map(Some)
}

/// Lists the cells, one a line.
pub fn run(data: &Path, area: Option<&Area>) -> Result<(), String> {
    let charts = engine::charts(data).map_err(|error| error.to_string())?;
    let catalogue = charts
        .catalogue(area)
        .map_err(|error| error.to_string())?
        .ok_or("no catalogue is held: job add chart-catalogue, then job run")?;
    let mut out = io::stdout().lock();
    catalogue
        .cells
        .iter()
        .try_for_each(|cell| {
            let installed = match cell.installed {
                Installation::NotInstalled => "",
                Installation::Older => ", installed, older",
                Installation::Current => ", installed",
            };
            writeln!(
                out,
                "{} 1:{} {} kB, edition {}.{} of {}{installed}: {}",
                cell.name,
                cell.scale,
                cell.size.div_ceil(1000),
                cell.edition,
                cell.update,
                cell.issued,
                // One line a cell, whatever the title holds.
                cell.title.replace(char::is_control, " "),
            )
        })
        .and_then(|()| {
            catalogue
                .withdrawn
                .iter()
                .try_for_each(|name| writeln!(out, "{name} is installed and no longer published"))
        })
        .map_err(|error| format!("cannot write: {error}"))
}
