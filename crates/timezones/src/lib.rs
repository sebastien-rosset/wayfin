//! The time zone file (SPEC-0155): the rules of each zone and the map from a position to a zone.
//!
//! The file is read from bytes. There is no clock, network or file access here: the caller gives
//! the bytes, the position and the instant. The format is written by `tools/build_zone_file.py`.

mod read;

use std::collections::BTreeMap;

use geodesy::Position;
use jiff::Timestamp;
use jiff::tz::{AmbiguousOffset, Offset, TimeZone};

/// The file built into the program.
pub const BUILT_IN: &[u8] = include_bytes!("../data/zones.tzf");

/// The largest file that is read, as stored.
pub const MOST_BYTES: usize = 20 * 1024 * 1024;

/// The largest file that is read, unpacked.
pub const MOST_UNPACKED: usize = 64 * 1024 * 1024;

/// Why a file cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// Larger than [`MOST_BYTES`] as stored or [`MOST_UNPACKED`] unpacked.
    TooLarge,
    /// Not gzip, cut short, or its checksum is wrong.
    Damaged,
    /// Not a time zone file, or one of another format.
    Format,
    /// A part of it cannot be read.
    Content,
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "too large for a time zone file",
            Self::Damaged => "damaged",
            Self::Format => "not a time zone file of this format",
            Self::Content => "its content cannot be read",
        })
    }
}

impl std::error::Error for ReadError {}

/// How often a clock of a zone shows a date and time, and the offsets in seconds ahead of UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// Once, by this offset.
    Once(i32),
    /// Never: the clock goes forward past it.
    Never {
        /// The offset before the change.
        before: i32,
        /// The offset after it.
        after: i32,
    },
    /// Twice: the clock goes back over it.
    Twice {
        /// The offset the first time.
        before: i32,
        /// The offset the second time.
        after: i32,
    },
}

/// Coordinates in the file are whole ten-thousandths of a degree.
const SCALE: f64 = 10_000.0;

/// Half a turn of longitude in the file's units.
const HALF_TURN: i64 = 1_800_000;

/// A time zone file that was read. The default is empty: it knows no zone but the nautical names.
#[derive(Debug, Default)]
pub struct ZoneFile {
    made: u64,
    rules_release: String,
    map_release: String,
    attribution: String,
    rules: Vec<TimeZone>,
    names: Vec<String>,
    /// From a name to its place in `rules`.
    zones: BTreeMap<String, usize>,
    areas: Vec<Area>,
}

/// One polygon of the map: an outline and the holes in it.
#[derive(Debug)]
struct Area {
    /// The place of its zone in `names`.
    zone: usize,
    rings: Vec<Vec<(i64, i64)>>,
    west: i64,
    east: i64,
    south: i64,
    north: i64,
}

impl Area {
    /// The size of its bounding box, by which the finer of two overlapping areas is taken.
    fn size(&self) -> i64 {
        (self.east - self.west).saturating_mul(self.north - self.south)
    }

    /// Whether a point is inside: a line to the east of it crosses the rings an odd number of
    /// times.
    fn contains(&self, x: i64, y: i64) -> bool {
        if x < self.west || x > self.east || y < self.south || y > self.north {
            return false;
        }
        let mut inside = false;
        for ring in &self.rings {
            let mut last = ring.last().copied();
            for &(bx, by) in ring {
                if let Some((ax, ay)) = last
                    && (ay > y) != (by > y)
                {
                    // `x < ax + (bx - ax) * (y - ay) / (by - ay)`, without dividing.
                    let left = i128::from(x - ax) * i128::from(by - ay);
                    let right = i128::from(bx - ax) * i128::from(y - ay);
                    if (by > ay && left < right) || (by < ay && left > right) {
                        inside = !inside;
                    }
                }
                last = Some((bx, by));
            }
        }
        inside
    }
}

impl ZoneFile {
    /// Reads a file.
    ///
    /// # Errors
    ///
    /// See [`ReadError`]. No bytes make it panic.
    pub fn read(bytes: &[u8]) -> Result<Self, ReadError> {
        read::read(bytes)
    }

    /// When the file was made, in seconds since 1970 UTC.
    #[must_use]
    pub fn made(&self) -> u64 {
        self.made
    }

    /// The release of the IANA time zone database its rules are from.
    #[must_use]
    pub fn rules_release(&self) -> &str {
        &self.rules_release
    }

    /// The release of the zone map.
    #[must_use]
    pub fn map_release(&self) -> &str {
        &self.map_release
    }

    /// Whom the map is from and under which licence.
    #[must_use]
    pub fn attribution(&self) -> &str {
        &self.attribution
    }

    /// The name of the zone at a position: of a country on land and in its territorial waters,
    /// farther out the nautical zone by longitude.
    #[must_use]
    pub fn zone_at(&self, position: Position) -> &str {
        let longitude = position.longitude_degrees();
        #[allow(clippy::cast_possible_truncation)]
        let (mut x, y) = (
            (longitude * SCALE).round() as i64,
            (position.latitude_degrees() * SCALE).round() as i64,
        );
        if x >= HALF_TURN {
            x -= 2 * HALF_TURN;
        }
        self.areas
            .iter()
            .filter(|area| area.contains(x, y))
            .min_by_key(|area| area.size())
            .and_then(|area| self.names.get(area.zone))
            .map_or_else(|| nautical(longitude), String::as_str)
    }

    /// How far the clocks of a zone are ahead of UTC at an instant (seconds since 1970), in
    /// seconds; `None` for a name the file does not have, or an instant no calendar has.
    #[must_use]
    pub fn offset(&self, zone: &str, unix_seconds: i64) -> Option<i32> {
        let rules = self.rules.get(*self.zones.get(zone)?)?;
        let instant = Timestamp::from_second(unix_seconds).ok()?;
        Some(rules.to_offset(instant).seconds())
    }

    /// How a clock of a zone shows a date and time, given as the seconds since 1970 of that clock;
    /// `None` for a name the file does not have, or a date no calendar has.
    #[must_use]
    pub fn shown(&self, zone: &str, clock_seconds: i64) -> Option<Shown> {
        let rules = self.rules.get(*self.zones.get(zone)?)?;
        let clock = Offset::UTC.to_datetime(Timestamp::from_second(clock_seconds).ok()?);
        Some(match rules.to_ambiguous_timestamp(clock).offset() {
            AmbiguousOffset::Unambiguous { offset } => Shown::Once(offset.seconds()),
            AmbiguousOffset::Gap { before, after } => Shown::Never {
                before: before.seconds(),
                after: after.seconds(),
            },
            AmbiguousOffset::Fold { before, after } => Shown::Twice {
                before: before.seconds(),
                after: after.seconds(),
            },
        })
    }
}

/// One polygon of the zone map, in degrees.
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon<'a> {
    /// The name of its zone.
    pub zone: &'a str,
    /// Its outline and holes: longitude and latitude. Each closes on itself.
    pub rings: Vec<Vec<(f64, f64)>>,
}

impl ZoneFile {
    /// The polygons whose bounding box meets a box of degrees. `west` is not above `east`.
    #[must_use]
    pub fn polygons_in(&self, south: f64, north: f64, west: f64, east: f64) -> Vec<Polygon<'_>> {
        #[allow(clippy::cast_precision_loss)]
        let degrees = |value: i64| value as f64 / SCALE;
        self.areas
            .iter()
            .filter(|area| {
                degrees(area.west) <= east
                    && degrees(area.east) >= west
                    && degrees(area.south) <= north
                    && degrees(area.north) >= south
            })
            .filter_map(|area| {
                let zone = self.names.get(area.zone)?;
                let rings = area
                    .rings
                    .iter()
                    .map(|ring| {
                        ring.iter()
                            .map(|&(x, y)| (degrees(x), degrees(y)))
                            .collect()
                    })
                    .collect();
                Some(Polygon { zone, rings })
            })
            .collect()
    }

    /// The first instant after `unix_seconds` at which a zone's offset changes, with the offset
    /// from then; `None` for a zone that keeps one offset, or a name the file does not have.
    #[must_use]
    pub fn next_change(&self, zone: &str, unix_seconds: i64) -> Option<(i64, i32)> {
        // Transitions that keep the offset (a new name only) are few in a row.
        const LOOKED: usize = 16;
        let rules = self.rules.get(*self.zones.get(zone)?)?;
        let instant = Timestamp::from_second(unix_seconds).ok()?;
        let now = rules.to_offset(instant).seconds();
        rules
            .following(instant)
            .take(LOOKED)
            .find(|change| change.offset().seconds() != now)
            .map(|change| (change.timestamp().as_second(), change.offset().seconds()))
    }
}

/// The nautical zone of a longitude: 15 degrees to the hour. The names count the other way from
/// the offsets: `Etc/GMT+3` is three hours behind.
fn nautical(longitude: f64) -> &'static str {
    const NAMES: [&str; 25] = [
        "Etc/GMT+12",
        "Etc/GMT+11",
        "Etc/GMT+10",
        "Etc/GMT+9",
        "Etc/GMT+8",
        "Etc/GMT+7",
        "Etc/GMT+6",
        "Etc/GMT+5",
        "Etc/GMT+4",
        "Etc/GMT+3",
        "Etc/GMT+2",
        "Etc/GMT+1",
        "Etc/GMT",
        "Etc/GMT-1",
        "Etc/GMT-2",
        "Etc/GMT-3",
        "Etc/GMT-4",
        "Etc/GMT-5",
        "Etc/GMT-6",
        "Etc/GMT-7",
        "Etc/GMT-8",
        "Etc/GMT-9",
        "Etc/GMT-10",
        "Etc/GMT-11",
        "Etc/GMT-12",
    ];
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let index = ((longitude / 15.0).round().clamp(-12.0, 12.0) + 12.0) as usize;
    NAMES.get(index).copied().unwrap_or("Etc/GMT")
}
