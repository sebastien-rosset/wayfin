//! The world map of a data directory (SPEC-0286).

use std::path::{Path, PathBuf};

use chart::world::{MAX_WORLD_BYTES, World};
use engine_api::{Area, WorldMap, WorldMapError, WorldMapRead};

/// The map's file, in a data directory and beside the program.
pub(crate) const FILE: &str = "world-map.bin";

pub(crate) fn read_file(path: &Path) -> Result<World, WorldMapError> {
    let unread =
        |error: std::io::Error| WorldMapError::Unreadable(format!("{}: {error}", path.display()));
    let length = std::fs::metadata(path).map_err(unread)?.len();
    if length > MAX_WORLD_BYTES as u64 {
        return Err(WorldMapError::Unreadable("it is over its limit".to_owned()));
    }
    World::open(std::fs::read(path).map_err(unread)?)
}

/// Where the map that came with the program is.
pub(crate) fn beside_program() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    Some(program.with_file_name(FILE))
}

/// The map in use: the later built of the downloaded one and the one that came with the program.
#[derive(Debug)]
pub(crate) struct WorldMaps(Result<Option<World>, WorldMapError>);

impl WorldMaps {
    pub(crate) fn open(data: &Path, bundled: Option<&Path>) -> Self {
        let paths = [
            Some(data.join(FILE)),
            bundled.map(PathBuf::from).or_else(beside_program),
        ];
        let (mut best, mut why) = (None::<World>, None);
        for path in paths.into_iter().flatten().filter(|path| path.exists()) {
            match read_file(&path).and_then(|world| world.check().map(|()| world)) {
                Ok(world) if best.as_ref().is_none_or(|best| best.made() < world.made()) => {
                    best = Some(world);
                }
                Ok(_) => {}
                Err(error) => why = Some(error),
            }
        }
        // A damaged one is passed over while another reads.
        Self(match (best, why) {
            (None, Some(why)) => Err(why),
            (best, _) => Ok(best),
        })
    }
}

impl WorldMapRead for WorldMaps {
    fn world_map(&self, area: &Area, level: u8) -> Result<Option<WorldMap>, WorldMapError> {
        match &self.0 {
            Ok(Some(world)) => world.read(area, level).map(Some),
            Ok(None) => Ok(None),
            Err(why) => Err(why.clone()),
        }
    }
}
