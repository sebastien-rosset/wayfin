//! What NOAA's public S-111 files are found by (SPEC-0281): the exchange catalogue of a run, which
//! names its tiles and their boxes, and the listing of the runs of a day.
//!
//! Both are untrusted: read or refused, never a panic.

use quick_xml::Reader;
use quick_xml::events::Event;

#[cfg(test)]
mod tests;

/// The largest catalogue or listing read: the largest seen is under 1 MB.
pub const MOST_BYTES: usize = 8 << 20;
/// More tiles than any model has (628 were seen in a day of four runs).
const MOST_TILES: usize = 5_000;

/// Why a catalogue or listing is not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Over a limit.
    TooLarge,
    /// Not the XML expected.
    Damaged,
    /// A file name that is not a plain name of an HDF5 file.
    Name,
}

/// One tile of a run: its file and where its points are, in degrees.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    /// The file's name, safe to put in an address: letters, digits, `_`, `-` and one `.h5`.
    pub name: String,
    /// Southern edge.
    pub south: f64,
    /// Western edge.
    pub west: f64,
    /// Northern edge.
    pub north: f64,
    /// Eastern edge.
    pub east: f64,
}

fn plain(name: &str) -> bool {
    name.strip_suffix(".h5").is_some_and(|stem| {
        !stem.is_empty()
            && stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

/// Walks the XML, giving `on` each element's local name as it ends, with the text it held directly.
/// An element left open refuses the whole.
fn walk(
    bytes: &[u8],
    mut on: impl FnMut(&str, &str) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    if bytes.len() > MOST_BYTES {
        return Err(Refusal::TooLarge);
    }
    let mut reader = Reader::from_reader(bytes);
    let mut text = String::new();
    let (mut depth, mut elements) = (0_usize, 0_usize);
    loop {
        match reader.read_event().map_err(|_| Refusal::Damaged)? {
            Event::Start(_) => {
                depth += 1;
                elements += 1;
                text.clear();
            }
            Event::Empty(empty) => {
                elements += 1;
                on(empty.local_name().as_ref(), "")?;
            }
            Event::Text(part) => {
                // Names and numbers hold no references, so one that does is left as written.
                let part: &str = &part;
                text.push_str(part);
            }
            Event::End(end) => {
                depth = depth.checked_sub(1).ok_or(Refusal::Damaged)?;
                on(end.local_name().as_ref(), text.trim())?;
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if depth == 0 && elements > 0 {
        Ok(())
    } else {
        Err(Refusal::Damaged)
    }
}

/// The tiles of an exchange catalogue.
///
/// # Errors
///
/// When it cannot be read, has no tile, or has one without a plain name and a box on the globe.
pub fn catalogue(bytes: &[u8]) -> Result<Vec<Tile>, Refusal> {
    let mut tiles = Vec::new();
    let mut name: Option<String> = None;
    let mut edges: [Option<f64>; 4] = [None; 4];
    // The number is inside its edge's element, and ends before it.
    let mut number = None;
    walk(bytes, |element, text| {
        let mut edge = |at: usize, number: &mut Option<f64>| edges[at] = number.take();
        match element {
            "fileName" => name = Some(text.to_owned()),
            "Decimal" => number = text.parse::<f64>().ok().filter(|n| n.is_finite()),
            "southBoundLatitude" => edge(0, &mut number),
            "westBoundLongitude" => edge(1, &mut number),
            "northBoundLatitude" => edge(2, &mut number),
            "eastBoundLongitude" => edge(3, &mut number),
            "S111_DatasetDiscoveryMetadata" => {
                let (Some(name), [Some(south), Some(west), Some(north), Some(east)]) =
                    (name.take(), std::mem::take(&mut edges))
                else {
                    return Err(Refusal::Damaged);
                };
                if !plain(&name) {
                    return Err(Refusal::Name);
                }
                let latitude = |d: f64| (-90.0..=90.0).contains(&d);
                let longitude = |d: f64| (-180.0..=180.0).contains(&d);
                if !(latitude(south) && latitude(north) && south <= north)
                    || !(longitude(west) && longitude(east))
                {
                    return Err(Refusal::Damaged);
                }
                if tiles.len() >= MOST_TILES {
                    return Err(Refusal::TooLarge);
                }
                tiles.push(Tile {
                    name,
                    south,
                    west,
                    north,
                    east,
                });
            }
            _ => {}
        }
        Ok(())
    })?;
    if tiles.is_empty() {
        return Err(Refusal::Damaged);
    }
    Ok(tiles)
}

/// The hours of the runs that a listing of a day's folders names, in order.
///
/// # Errors
///
/// When it cannot be read.
pub fn hours(bytes: &[u8]) -> Result<Vec<u8>, Refusal> {
    let mut hours = Vec::new();
    let mut prefix = None;
    walk(bytes, |element, text| {
        match element {
            "Prefix" => prefix = Some(text.to_owned()),
            "CommonPrefixes" => {
                let hour = prefix
                    .take()
                    .and_then(|p| p.strip_suffix('/')?.rsplit('/').next()?.parse::<u8>().ok());
                if let Some(hour) = hour.filter(|hour| *hour < 24) {
                    hours.push(hour);
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    hours.sort_unstable();
    hours.dedup();
    Ok(hours)
}
