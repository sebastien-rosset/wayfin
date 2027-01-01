//! The job that fetches a newer world map (SPEC-0286).

#[cfg(test)]
mod tests;

use super::{Files, Outcome};
use crate::download::file;
use crate::world::{FILE, read_file};

/// Where the map is published: a release of the repository, by its address in the manifest.
const PUBLISHED: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/releases/download/world-map/world-map.bin"
);
/// About the bytes of the map.
pub(super) const BYTES: u64 = 8_000_000;

impl Files<'_> {
    /// Fetches the published map, and keeps it when it reads whole and is no older than the one
    /// held.
    pub(super) fn world_map(&self, progress: &mut dyn FnMut(usize, usize) -> bool) -> Outcome {
        #[cfg(test)]
        let (address, https) = self.from.as_ref().map_or_else(
            || (PUBLISHED.to_owned(), true),
            |from| (format!("{from}/world-map.bin"), false),
        );
        #[cfg(not(test))]
        let (address, https) = (PUBLISHED.to_owned(), true);
        let held = self.data.join(FILE);
        let made = read_file(&held)
            .and_then(|world| world.check().map(|()| world.made().to_owned()))
            .ok();
        // A damaged one is fetched again, although the server's has not changed.
        if made.is_none() {
            let _ = std::fs::remove_file(file::beside(&held, ".tag"));
        }
        self.replace_whole(
            &address,
            https,
            &held,
            chart::world::MAX_WORLD_BYTES as u64,
            &|new| {
                let world = read_file(new).map_err(|error| error.to_string())?;
                world.check().map_err(|error| error.to_string())?;
                Ok(made.as_deref().is_none_or(|made| made <= world.made()))
            },
            progress,
        )
    }
}
