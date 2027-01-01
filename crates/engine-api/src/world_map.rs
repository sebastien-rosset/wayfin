//! The coarse map of the world that is there before any chart (SPEC-0286). It is not a chart:
//! no route check or router reads it.

use std::fmt;

use crate::{Area, Position};

/// The levels of detail: 0 for the whole world, 2 the finest.
pub const WORLD_MAP_LEVELS: u8 = 3;

/// A named place.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceName {
    /// Its name.
    pub name: String,
    /// Where to write it: a town, or the middle of a sea.
    pub position: Position,
    /// The lower, the more important.
    pub rank: u8,
}

/// What the world map holds of an area at one level.
///
/// Each list of rings is filled by the even-odd rule, and the lakes lie over the land. The rings
/// are cut along a grid, so an edge is not always a coast.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorldMap {
    /// The day the map was built, as `YYYY-MM-DD`.
    pub made: String,
    /// The credit its licences ask to be given where it is shown.
    pub credit: String,
    /// Land.
    pub land: Vec<Vec<Position>>,
    /// Water within the land.
    pub lakes: Vec<Vec<Position>>,
    /// Places of the area, the most important first.
    pub names: Vec<PlaceName>,
}

/// Why the world map is not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldMapError {
    /// The area or the level is not one.
    BadRequest,
    /// The file is not a world map, or is damaged.
    Unreadable(String),
}

impl fmt::Display for WorldMapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRequest => f.write_str("that is not an area and a level of 0 to 2"),
            Self::Unreadable(why) => write!(f, "the world map cannot be read: {why}"),
        }
    }
}

impl std::error::Error for WorldMapError {}

/// Reading the world map.
pub trait WorldMapRead {
    /// What the map holds of the tiles that meet the area, at a level of 0 to 2; none where no
    /// map is installed.
    ///
    /// # Errors
    ///
    /// The area or level is not one, or the map is damaged.
    fn world_map(&self, area: &Area, level: u8) -> Result<Option<WorldMap>, WorldMapError>;
}
