//! What NOAA publishes, as its catalogue says it (SPEC-0285).

use crate::Position;

/// Whether a published cell is among the installed charts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Installation {
    /// It is not.
    #[default]
    NotInstalled,
    /// In an older edition or update, or marked behind.
    Older,
    /// As published.
    Current,
}

/// A cell that can be downloaded.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogueCell {
    /// Its name: 1 to 8 capital letters and digits.
    pub name: String,
    /// What the publisher calls it.
    pub title: String,
    /// The denominator of its compilation scale.
    pub scale: u32,
    /// The outlines of what it covers, each a ring of positions.
    pub coverage: Vec<Vec<Position>>,
    /// The bytes of its download.
    pub size: u64,
    /// The edition published.
    pub edition: u32,
    /// The last update published.
    pub update: u32,
    /// The day of issue, as `YYYY-MM-DD`.
    pub issued: String,
    /// The Coast Guard districts it is filed under.
    pub districts: Vec<u8>,
    /// The two letters of the states it is filed under.
    pub states: Vec<String>,
    /// Whether it is installed.
    pub installed: Installation,
}

/// The catalogue as it is held.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartCatalogue {
    /// When the publisher made it, as it writes it.
    pub made: String,
    /// The cells in force, in the order of their names.
    pub cells: Vec<CatalogueCell>,
    /// The installed cells of the publisher that it no longer has in force, cancelled or replaced,
    /// in the order of their names; all of them whatever area was asked (SPEC-0285).
    pub withdrawn: Vec<String>,
}

/// The names of the cells a job is for.
pub const MAX_JOB_CELLS: usize = 500;

/// Whether a text is a cell name as a job takes it.
#[must_use]
pub fn is_cell_name(name: &str) -> bool {
    (1..=8).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}
