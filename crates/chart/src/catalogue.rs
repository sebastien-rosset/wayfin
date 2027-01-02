//! NOAA's ENC product catalogue, `ENCProdCat.xml` (SPEC-0285). Only what choosing and downloading
//! a cell needs is read, and the addresses it writes are not: they are made from the names.

#[cfg(test)]
mod tests;

use engine_api::{Area, CatalogueCell, ChartCatalogue, Installation, Position, is_cell_name};
use quick_xml::XmlVersion;
use quick_xml::events::Event;
use quick_xml::reader::Reader;

/// The most bytes a catalogue may have; NOAA's had 10.5 million on 2026-12-31.
pub const MAX_CATALOGUE_BYTES: usize = 64 << 20;
const MAX_CELLS: usize = 50_000;
const MAX_VERTICES: usize = 2_000_000;
/// The most elements inside one another.
const MAX_DEPTH: usize = 16;
/// The longest text that is read of one element.
const MAX_TEXT: usize = 512;

/// Why a text is not read as a catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogueRefused {
    /// It is over a limit.
    TooLarge,
    /// It is not sound XML, declares a document type, or is not a catalogue with a cell in it.
    Damaged,
}

impl std::fmt::Display for CatalogueRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "the catalogue is over a limit",
            Self::Damaged => "that is not a chart catalogue",
        })
    }
}

impl std::error::Error for CatalogueRefused {}

/// A cell as it is being read.
#[derive(Default)]
struct Reading {
    name: String,
    title: String,
    status: String,
    scale: Option<u32>,
    size: Option<u64>,
    edition: Option<u32>,
    update: Option<u32>,
    issued: String,
    districts: Vec<u8>,
    states: Vec<String>,
    coverage: Vec<Vec<Position>>,
    ring: Vec<Position>,
    interior: bool,
    latitude: Option<f64>,
    longitude: Option<f64>,
}

impl Reading {
    /// The cell, when it is in force and says all that is needed of it.
    fn cell(self) -> Option<CatalogueCell> {
        if self.status != "Active" || !is_cell_name(&self.name) {
            return None;
        }
        Some(CatalogueCell {
            name: self.name,
            title: self.title,
            scale: self.scale?,
            coverage: self.coverage,
            size: self.size?,
            edition: self.edition?,
            update: self.update?,
            issued: self.issued,
            districts: self.districts,
            states: self.states,
            installed: Installation::NotInstalled,
        })
    }

    fn take(&mut self, parent: &str, name: &str, value: &str) {
        match (parent, name) {
            ("cell", "name") => value.clone_into(&mut self.name),
            ("cell", "lname") => value.clone_into(&mut self.title),
            ("cell", "status") => value.clone_into(&mut self.status),
            ("cell", "cscale") => self.scale = value.parse().ok(),
            ("cell", "zipfile_size") => self.size = value.parse().ok(),
            ("cell", "edtn") => self.edition = value.parse().ok(),
            ("cell", "updn") => self.update = value.parse().ok(),
            ("cell", "isdt") => value.clone_into(&mut self.issued),
            (_, "coast_guard_district") => self.districts.extend(value.parse::<u8>()),
            (_, "state") => self.states.push(value.to_owned()),
            ("panel", "type") => self.interior = value == "I",
            ("vertex", "lat") => self.latitude = value.parse().ok(),
            ("vertex", "long") => self.longitude = value.parse().ok(),
            ("panel", "vertex") => {
                let (latitude, longitude) = (self.latitude.take(), self.longitude.take());
                if let (Some(latitude), Some(longitude)) = (latitude, longitude) {
                    self.ring
                        .extend(Position::from_degrees(latitude, longitude).ok());
                }
            }
            (_, "panel") => {
                // A hole in what a cell covers is kept as covered: it only adds a cell.
                let ring = std::mem::take(&mut self.ring);
                if !std::mem::take(&mut self.interior) && ring.len() >= 3 {
                    self.coverage.push(ring);
                }
            }
            _ => {}
        }
    }
}

/// Reads a catalogue: the cells in force, in the order of their names.
///
/// # Errors
///
/// It is over a limit or is not a catalogue.
pub fn read(bytes: &[u8]) -> Result<ChartCatalogue, CatalogueRefused> {
    use CatalogueRefused::{Damaged, TooLarge};
    if bytes.len() > MAX_CATALOGUE_BYTES {
        return Err(TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Damaged)?;
    let mut reader = Reader::from_str(text.strip_prefix('\u{feff}').unwrap_or(text));
    let mut open: Vec<String> = Vec::new();
    let (mut value, mut made) = (String::new(), String::new());
    let mut cells = Vec::new();
    let mut cell = Reading::default();
    let (mut rooted, mut vertices) = (false, 0_usize);
    loop {
        match reader.read_event().map_err(|_| Damaged)? {
            Event::Start(start) => {
                let name = start.local_name().as_ref().to_owned();
                if open.len() >= MAX_DEPTH || name.len() > MAX_TEXT {
                    return Err(Damaged);
                }
                if open.is_empty() {
                    if rooted || name != "EncProductCatalog" {
                        return Err(Damaged);
                    }
                    rooted = true;
                }
                if name == "cell" {
                    cell = Reading::default();
                } else if name == "vertex" {
                    vertices += 1;
                    if vertices > MAX_VERTICES {
                        return Err(TooLarge);
                    }
                }
                open.push(name);
                value.clear();
            }
            Event::End(_) => {
                let name = open.pop().ok_or(Damaged)?;
                let parent = open.last().map_or("", String::as_str);
                match (parent, name.as_str()) {
                    ("Header", "dt_valid") => value.trim().clone_into(&mut made),
                    ("EncProductCatalog", "cell") => {
                        cells.extend(std::mem::take(&mut cell).cell());
                        if cells.len() > MAX_CELLS {
                            return Err(TooLarge);
                        }
                    }
                    _ => cell.take(parent, &name, value.trim()),
                }
                value.clear();
            }
            Event::Text(text) => {
                if value.len() <= MAX_TEXT {
                    value.push_str(&text.xml_content(XmlVersion::Implicit1_0));
                }
            }
            Event::GeneralRef(reference) => {
                let character = match reference.resolve_char_ref().map_err(|_| Damaged)? {
                    Some(character) => character.to_string(),
                    None => {
                        let name = reference.xml_content(XmlVersion::Implicit1_0);
                        quick_xml::escape::resolve_predefined_entity(&name)
                            .ok_or(Damaged)?
                            .to_owned()
                    }
                };
                if value.len() <= MAX_TEXT {
                    value.push_str(&character);
                }
            }
            // A declared type could make entities that grow without end.
            Event::DocType(_) => return Err(Damaged),
            Event::Empty(_)
            | Event::CData(_)
            | Event::Decl(_)
            | Event::PI(_)
            | Event::Comment(_) => {}
            Event::Eof => break,
        }
    }
    // A cut file must not pass for a shorter catalogue.
    if !open.is_empty() || cells.is_empty() {
        return Err(Damaged);
    }
    cells.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(ChartCatalogue {
        made,
        cells,
        withdrawn: Vec::new(),
    })
}

/// Whether an area is one: south not above north, and both within the globe.
#[must_use]
pub fn is_area(area: &Area) -> bool {
    let latitude = |degrees: f64| (-90.0..=90.0).contains(&degrees);
    let longitude = |degrees: f64| (-180.0..=180.0).contains(&degrees);
    latitude(area.south)
        && latitude(area.north)
        && longitude(area.west)
        && longitude(area.east)
        && area.south <= area.north
}

type Point = (f64, f64);

/// Whether any of the outlines meets the area, their edges straight in latitude and longitude.
#[must_use]
pub fn meets(coverage: &[Vec<Position>], area: &Area) -> bool {
    // An area over 180° is looked at as reaching past it.
    let east = if area.east < area.west {
        area.east + 360.0
    } else {
        area.east
    };
    coverage.iter().any(|ring| {
        let ring = unwrapped(ring);
        [-360.0, 0.0, 360.0].iter().any(|shift| {
            let low = (area.west + shift, area.south);
            let high = (east + shift, area.north);
            ring_meets(&ring, low, high)
        })
    })
}

/// A ring with longitudes that do not jump at 180°.
fn unwrapped(ring: &[Position]) -> Vec<Point> {
    let mut last: Option<f64> = None;
    ring.iter()
        .map(|position| {
            let mut x = position.longitude_degrees();
            if let Some(last) = last {
                x += ((last - x) / 360.0).round() * 360.0;
            }
            last = Some(x);
            (x, position.latitude_degrees())
        })
        .collect()
}

fn ring_meets(ring: &[Point], low: Point, high: Point) -> bool {
    let within = |p: &Point| (low.0..=high.0).contains(&p.0) && (low.1..=high.1).contains(&p.1);
    let corners = [low, (high.0, low.1), high, (low.0, high.1)];
    let mut sides = corners.iter().zip(corners.iter().cycle().skip(1));
    ring.iter().any(within)
        || contains(ring, low)
        || sides.any(|(a, b)| edges(ring).any(|(c, d)| cross(*a, *b, c, d)))
}

fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
        .take(ring.len())
}

fn contains(ring: &[Point], (x, y): Point) -> bool {
    edges(ring)
        .filter(|(a, b)| (a.1 > y) != (b.1 > y))
        .filter(|(a, b)| x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0)
        .count()
        % 2
        == 1
}

/// Whether two segments cross; touching ends are found by the other tests.
fn cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let turn = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    turn(a, b, c) * turn(a, b, d) < 0.0 && turn(c, d, a) * turn(c, d, b) < 0.0
}
