//! The job that fetches a newer world map (SPEC-0286).

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use super::{Files, Outcome};
use crate::download::{file, published};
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
        let wanted = match published::of(&address, https) {
            Ok(wanted) => wanted,
            Err(why) => return Outcome::Short(why),
        };
        let sound = |path: &Path| {
            read_file(path)
                .and_then(|world| world.check().map(|()| world.made().to_owned()))
                .ok()
        };
        let made = sound(&held);
        if let Some(wanted) = &wanted {
            // Nothing is fetched that is here already (SPEC-0292).
            let with_program = self.bundled().and_then(|path| {
                sound(&path)?;
                std::fs::read(path).ok()
            });
            let with_program: Vec<&[u8]> = with_program.iter().map(Vec::as_slice).collect();
            let damaged = |_: &[u8]| made.is_some();
            let most = chart::world::MAX_WORLD_BYTES as u64;
            if published::held(wanted, &held, most, damaged, &with_program) {
                progress(1, 1);
                return Outcome::Complete;
            }
        }
        // A damaged one is fetched again, although the server's has not changed; so is one that
        // has not the published SHA-256.
        if made.is_none() || wanted.is_some() {
            let _ = std::fs::remove_file(file::beside(&held, ".tag"));
        }
        self.replace_whole(
            &address,
            https,
            &held,
            chart::world::MAX_WORLD_BYTES as u64,
            &|new| {
                let bytes = std::fs::read(new).map_err(|error| error.to_string())?;
                if wanted.is_some_and(|wanted| published::hash(&bytes) != wanted) {
                    return Err("the file does not have the published SHA-256".to_owned());
                }
                let world = read_file(new).map_err(|error| error.to_string())?;
                world.check().map_err(|error| error.to_string())?;
                Ok(made.as_deref().is_none_or(|made| made <= world.made()))
            },
            progress,
        )
    }

    /// The map that came with the program.
    fn bundled(&self) -> Option<PathBuf> {
        #[cfg(test)]
        return self.bundled.clone();
        #[cfg(not(test))]
        crate::world::beside_program()
    }
}
