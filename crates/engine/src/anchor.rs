//! The document of the anchor watch (SPEC-0106): `anchor.toml` in the data directory, read as it
//! changes and written when a client sets the watch.

use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use config::Kind as Holds;
use config::document::DocumentType;
use config::reference::{Doc, Safer};
use engine_api::AnchorSector;
use geodesy::Position;
use navcore::anchor::{MAX_RADIUS, MIN_RADIUS, Watch, sector_in_range};

use crate::inputs::documents::{Reading, Settled, field, label, read_file, required, text};

/// The name of the document.
pub const FILE: &str = "anchor.toml";

const fn number(unit: &'static str, min: f64, max: f64) -> Holds {
    Holds::Number { unit, min, max }
}

/// What the document is made of.
pub const DOCUMENT: DocumentType = DocumentType {
    title: "anchor watch",
    fields: &[
        required(
            "latitude",
            number("deg", -90.0, 90.0),
            "Of the anchor, north positive.", Doc::new("anchor watch", "Where the anchor is, in degrees north of the equator. With longitude and radius it sets the circle the boat must stay in.").related(&["longitude", "radius"])),
        required(
            "longitude",
            number("deg", -180.0, 180.0),
            "Of the anchor, east positive.", Doc::new("anchor watch", "Where the anchor is, in degrees east of Greenwich.").related(&["latitude", "radius"])),
        required(
            "radius",
            number("m", MIN_RADIUS, MAX_RADIUS),
            "How far from the anchor the boat may be.", Doc::new("anchor watch", "The anchor alarm sounds when the boat is further from the anchor than this. Larger allows more swing and is later to warn of dragging.").safer(Safer::Smaller).related(&["latitude", "longitude"])),
        field("sector_from", number("deg", 0.0, 360.0), "Where the allowed sector begins.", Doc::new("anchor watch", "The true bearing from the anchor at which the allowed sector begins, clockwise to sector_to. With neither, the boat may be all round.").absent("the whole circle").related(&["sector_to", "radius"])),
        field("sector_to", number("deg", 0.0, 360.0), "Where the allowed sector ends.", Doc::new("anchor watch", "The true bearing from the anchor at which the allowed sector ends.").absent("the whole circle").related(&["sector_from", "radius"])),
        field("by", text("^.{1,64}$", label), "Who set it.", Doc::new("anchor watch", "The name of the person or program that set the watch. It is only shown.").absent("shown as unknown")),
    ],
    tables: &[],
};

/// A watch as it is saved.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    /// The anchor and the radius.
    pub watch: Watch,
    /// Who set it.
    pub by: String,
}

/// The watch that the text describes, or everything that is wrong with it.
pub fn read(text: &str) -> Result<Saved, Vec<String>> {
    let fields = DOCUMENT.parse(text)?.fields;
    let found = fields
        .number("latitude")
        .zip(fields.number("longitude"))
        .zip(fields.number("radius"));
    let Some(((latitude, longitude), radius)) = found else {
        return Err(vec!["latitude, longitude, radius: missing".to_owned()]);
    };
    let anchor = Position::from_degrees(latitude, longitude)
        .map_err(|_| vec!["latitude, longitude: not a position".to_owned()])?;
    let sector = match (fields.number("sector_from"), fields.number("sector_to")) {
        (None, None) => None,
        (Some(from), Some(to)) => {
            let sector = AnchorSector {
                from: from.to_radians(),
                to: to.to_radians(),
            };
            if !sector_in_range(sector) {
                return Err(vec![
                    "sector_from, sector_to: not a sector of 10 to 350 deg".to_owned(),
                ]);
            }
            Some(sector)
        }
        _ => {
            return Err(vec![
                "sector_from, sector_to: one without the other".to_owned(),
            ]);
        }
    };
    Ok(Saved {
        watch: Watch {
            anchor,
            radius,
            sector,
        },
        by: fields.text("by").unwrap_or("unknown").to_owned(),
    })
}

/// The text of the document of this watch.
fn written(saved: &Saved) -> String {
    // A name is shown, not parsed: what would need escaping is left out.
    let by: String = saved
        .by
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '\\'))
        .take(64)
        .collect();
    let by = if by.is_empty() {
        "unknown".to_owned()
    } else {
        by
    };
    let sector = saved.watch.sector.map_or_else(String::new, |sector| {
        format!(
            "sector_from = {}\nsector_to = {}\n",
            sector.from.to_degrees(),
            sector.to.to_degrees()
        )
    });
    format!(
        "schema = 1\nlatitude = {}\nlongitude = {}\nradius = {}\n{sector}by = \"{by}\"\n",
        saved.watch.anchor.latitude_degrees(),
        saved.watch.anchor.longitude_degrees(),
        saved.watch.radius,
    )
}

/// What is in force after a reading.
#[derive(Debug, Default, PartialEq)]
pub struct Update {
    /// The watch that is to be on.
    pub saved: Option<Saved>,
    /// The document cannot be read; `saved` is then the last good one.
    pub unreadable: bool,
    /// What is wrong now and was not said after the reading before.
    pub problem: Option<String>,
}

/// The document as the readings of the data directory show it.
#[derive(Debug)]
pub struct Document {
    data: PathBuf,
    settled: Settled,
    good: Option<Saved>,
    said: Option<String>,
}

impl Document {
    /// The document of this data directory, not yet read.
    pub fn new(data: PathBuf) -> Self {
        Self {
            data,
            settled: Settled::default(),
            good: None,
            said: None,
        }
    }

    /// The watch that is in force.
    pub fn saved(&self) -> Option<&Saved> {
        self.good.as_ref()
    }

    /// Reads the file and says what is in force. A file counts once two readings in a row show it
    /// the same, as other documents do; a data directory that is gone changes nothing.
    pub fn look(&mut self) -> Update {
        let mut reading = Reading::new();
        let path = self.data.join(FILE);
        if !self.data.is_dir() {
            return Update {
                saved: self.good.clone(),
                unreadable: self.said.is_some(),
                problem: None,
            };
        }
        match std::fs::symlink_metadata(&path) {
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            _ => {
                reading.insert(FILE.to_owned(), read_file(&path));
            }
        }
        self.settled.update(reading);
        let found = self.settled.files().get(FILE).map(|file| {
            file.as_ref()
                .map_err(Clone::clone)
                .and_then(|text| read(text).map_err(|why| why.join("; ")))
        });
        let mut wrong = None;
        match found {
            None => self.good = None,
            Some(Ok(saved)) => self.good = Some(saved),
            Some(Err(why)) => wrong = Some(format!("{FILE}: {why}")),
        }
        let problem = wrong.clone().filter(|why| self.said.as_ref() != Some(why));
        let unreadable = wrong.is_some();
        self.said = wrong;
        Update {
            saved: self.good.clone(),
            unreadable,
            problem,
        }
    }

    /// Saves this watch, or removes the document. What is written counts at once.
    pub fn save(&mut self, saved: Option<Saved>) -> io::Result<()> {
        let path = self.data.join(FILE);
        let text = saved.as_ref().map(written);
        match &text {
            Some(text) => {
                // Whole or not at all: a half-written watch would be no watch after a power cut.
                let part = self.data.join(format!("{FILE}.part"));
                let mut file = File::create(&part)?;
                file.write_all(text.as_bytes())?;
                file.sync_all()?;
                std::fs::rename(&part, &path)?;
                sync_folder(&self.data);
            }
            None => match std::fs::remove_file(&path) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
                _ => sync_folder(&self.data),
            },
        }
        self.settled.put(FILE, text.map(Ok));
        self.good = saved;
        self.said = None;
        Ok(())
    }

    /// Whether there is a file, readable or not.
    pub fn is_there(&self) -> bool {
        self.settled.files().contains_key(FILE)
    }
}

/// Makes a change of the folder last through a loss of power, where the system can open a folder.
fn sync_folder(folder: &Path) {
    if let Ok(folder) = File::open(folder) {
        let _ = folder.sync_all();
    }
}

#[cfg(test)]
mod tests;
