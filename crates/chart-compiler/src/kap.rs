//! The reader of BSB/KAP raster charts (SPEC-0237, ADR-0049): a text header, then a row of runs of
//! palette numbers for each line of the picture. The layout follows GDAL's `bsb_read.c` (MIT), as a
//! reference.

#[cfg(test)]
pub(crate) mod tests;

use std::borrow::Cow;
use std::fmt;

/// What an obfuscated file has added to every byte.
const HIDDEN_BY: u8 = 9;

/// The most bytes of a file.
pub const MAX_FILE: usize = 1 << 29;
/// The most pixels of a side of the picture.
pub const MAX_SIDE: u32 = 40_000;
/// The most pixels of the picture.
pub const MAX_PIXELS: u64 = 400_000_000;
/// The most bytes of the header.
const MAX_HEADER: usize = 1 << 20;
/// The most `REF` or `PLY` records.
const MAX_POINTS: usize = 4096;
/// The most characters of a name or a number.
const MAX_TEXT: usize = 200;

/// A pixel and the position it is at, as the header gives them (the chart's own datum).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reference {
    /// From the west edge of the picture.
    pub x: f64,
    /// From the north edge.
    pub y: f64,
    /// Degrees, north positive.
    pub latitude: f64,
    /// Degrees, east positive.
    pub longitude: f64,
}

/// A raster chart as read from its file.
#[derive(Debug, Clone, PartialEq)]
pub struct Kap {
    /// The producer's number.
    pub number: String,
    /// The chart's title.
    pub name: String,
    /// The scale's denominator.
    pub scale: Option<u32>,
    /// Whether its projection is Mercator.
    pub mercator: bool,
    /// Pixels across.
    pub width: u32,
    /// Pixels down.
    pub height: u32,
    /// The colour of palette number `n` is at `n`; number 0 is no colour.
    pub palette: Vec<Option<[u8; 3]>>,
    /// The `REF` points.
    pub references: Vec<Reference>,
    /// The corners of the charted area, latitude and longitude; empty when the file has none.
    pub outline: Vec<(f64, f64)>,
    /// Degrees of latitude and longitude that give WGS84 when added to a position of the chart.
    pub shift: (f64, f64),
    /// The palette number of each pixel, row by row from the north.
    pub pixels: Vec<u8>,
}

/// Why a file is not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KapError {
    /// It is not a KAP chart.
    NotAChart,
    /// It ends early or a row is damaged.
    CutShort,
    /// Over a limit.
    TooLarge,
    /// No name or number.
    NoName,
    /// No size.
    NoSize,
    /// No colours.
    NoPalette,
    /// Too few or bad `REF` points.
    TooFewReferences,
    /// A datum other than WGS84 without `DTM`.
    UnknownDatum,
}

impl fmt::Display for KapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAChart => "it is not a KAP chart",
            Self::CutShort => "it is cut short or damaged",
            Self::TooLarge => "it is larger than the limit",
            Self::NoName => "it has no name or number",
            Self::NoSize => "it does not say its size",
            Self::NoPalette => "it has no colours",
            Self::TooFewReferences => "it has too few reference points",
            Self::UnknownDatum => "its datum is not WGS84 and it gives no shift to it",
        })
    }
}

/// The header's records, each with its continuation lines joined.
fn records(header: &str) -> Vec<(String, String)> {
    let mut records: Vec<(String, String)> = Vec::new();
    for line in header.lines() {
        if line.starts_with('!') {
            continue;
        }
        if line.starts_with(' ') {
            if let Some((_, value)) = records.last_mut() {
                value.push(',');
                value.push_str(line.trim());
            }
        } else if let Some((tag, value)) = line.split_once('/') {
            records.push((tag.to_owned(), value.trim().to_owned()));
        }
    }
    records
}

/// The value of `key` among the `KEY=value` fields of a record.
fn field<'a>(value: &'a str, key: &str) -> Option<&'a str> {
    value
        .split(',')
        .find_map(|part| part.trim().strip_prefix(key)?.strip_prefix('='))
        .map(str::trim)
}

/// The value of `RA`, which is followed by a second field without a key.
fn size(value: &str) -> Option<(u32, u32)> {
    let mut parts = value.split(',').map(str::trim);
    let width = parts.find_map(|part| part.strip_prefix("RA="))?;
    let width: Vec<&str> = std::iter::once(width).chain(parts).collect();
    // `NOS/` gives two numbers before the size.
    let numbers: Vec<u32> = width.iter().map_while(|text| text.parse().ok()).collect();
    match numbers[..] {
        [width, height] | [_, _, width, height] => Some((width, height)),
        _ => None,
    }
}

fn numbers<const N: usize>(value: &str) -> Option<[f64; N]> {
    let mut parts = value.split(',');
    let mut numbers = [0.0; N];
    for number in &mut numbers {
        let read: f64 = parts.next()?.trim().parse().ok()?;
        if !read.is_finite() {
            return None;
        }
        *number = read;
    }
    Some(numbers)
}

fn on_earth(latitude: f64, longitude: f64) -> bool {
    latitude.abs() <= 90.0 && longitude.abs() <= 180.0
}

fn text(value: Option<&str>) -> Option<String> {
    let value = value?;
    (!value.is_empty()).then(|| value.chars().take(MAX_TEXT).collect())
}

/// What the header says; the pixels are empty.
fn header(records: &[(String, String)]) -> Result<Kap, KapError> {
    let mut kap = Kap {
        number: String::new(),
        name: String::new(),
        scale: None,
        mercator: false,
        width: 0,
        height: 0,
        palette: vec![None; 128],
        references: Vec::new(),
        outline: Vec::new(),
        shift: (0.0, 0.0),
        pixels: Vec::new(),
    };
    let mut datum = String::new();
    let mut shifted = false;
    let mut chart = false;
    for (tag, value) in records {
        match tag.as_str() {
            "BSB" | "NOS" => {
                chart = true;
                kap.name = text(field(value, "NA")).unwrap_or_default();
                kap.number = text(field(value, "NU")).unwrap_or_default();
                (kap.width, kap.height) = size(value).ok_or(KapError::NoSize)?;
            }
            "KNP" => {
                kap.scale = field(value, "SC").and_then(|scale| scale.parse().ok());
                datum = field(value, "GD").unwrap_or_default().to_owned();
                kap.mercator =
                    field(value, "PR").is_some_and(|pr| pr.eq_ignore_ascii_case("mercator"));
            }
            "RGB" => {
                let mut parts = value.split(',').map(|part| part.trim().parse::<u8>().ok());
                let mut next = || parts.next().flatten().ok_or(KapError::NoPalette);
                let (n, colour) = (next()?, [next()?, next()?, next()?]);
                if let Some(place) = kap.palette.get_mut(usize::from(n))
                    && n > 0
                {
                    *place = Some(colour);
                }
            }
            "REF" => {
                let [_, x, y, latitude, longitude] =
                    numbers(value).ok_or(KapError::TooFewReferences)?;
                if !on_earth(latitude, longitude) || kap.references.len() == MAX_POINTS {
                    return Err(KapError::TooFewReferences);
                }
                kap.references.push(Reference {
                    x,
                    y,
                    latitude,
                    longitude,
                });
            }
            "PLY" => {
                if let Some([_, latitude, longitude]) = numbers(value)
                    && on_earth(latitude, longitude)
                    && kap.outline.len() < MAX_POINTS
                {
                    kap.outline.push((latitude, longitude));
                }
            }
            "DTM" => {
                if let Some([latitude, longitude]) = numbers(value) {
                    kap.shift = (latitude / 3600.0, longitude / 3600.0);
                    shifted = true;
                }
            }
            _ => {}
        }
    }
    if !chart {
        return Err(KapError::NotAChart);
    }
    if kap.name.is_empty() || kap.number.is_empty() {
        return Err(KapError::NoName);
    }
    if kap.width == 0 || kap.height == 0 {
        return Err(KapError::NoSize);
    }
    if kap.width > MAX_SIDE
        || kap.height > MAX_SIDE
        || u64::from(kap.width) * u64::from(kap.height) > MAX_PIXELS
    {
        return Err(KapError::TooLarge);
    }
    if kap.palette.iter().all(Option::is_none) {
        return Err(KapError::NoPalette);
    }
    let needed = if kap.mercator { 3 } else { 6 };
    if kap.references.len() < needed {
        return Err(KapError::TooFewReferences);
    }
    if !datum.eq_ignore_ascii_case("WGS84") && !shifted {
        return Err(KapError::UnknownDatum);
    }
    Ok(kap)
}

/// A number written seven bits to a byte, the high bit set on all but the last; `value` holds the
/// bits of the first byte.
fn continued(mut byte: u8, mut value: u64, rest: &mut std::slice::Iter<'_, u8>) -> Option<u64> {
    while byte & 0x80 != 0 {
        byte = *rest.next()?;
        value = value
            .checked_mul(128)?
            .checked_add(u64::from(byte & 0x7f))?;
    }
    Some(value)
}

/// Fills one row from its runs, which begin with the row's number.
fn row(rest: &mut std::slice::Iter<'_, u8>, bits: u8, pixels: &mut [u8]) -> Option<()> {
    let first = *rest.next()?;
    continued(first, u64::from(first & 0x7f), rest)?;
    let shift = 7 - bits;
    let mut at = 0_usize;
    loop {
        let byte = *rest.next()?;
        if byte == 0 {
            return Some(());
        }
        let number = (byte & 0x7f) >> shift;
        let more = continued(byte, u64::from(byte & ((1 << shift) - 1)), rest)?;
        let length = usize::try_from(more)
            .unwrap_or(usize::MAX)
            .saturating_add(1);
        let end = at.saturating_add(length).min(pixels.len());
        pixels.get_mut(at..end)?.fill(number);
        at = end;
    }
}

/// Whether the start of a file holds the record that a chart begins with.
fn tagged(start: &[u8]) -> bool {
    start.windows(4).any(|tag| tag == b"BSB/" || tag == b"NOS/")
}

/// Reads the whole file.
///
/// # Errors
///
/// The file is not a KAP chart, is damaged, lacks what placing it needs or is over a limit.
pub fn read(bytes: &[u8]) -> Result<Kap, KapError> {
    if bytes.len() > MAX_FILE {
        return Err(KapError::TooLarge);
    }
    // A `.NOS` or `.NO1` file is the same chart with 9 added to every byte.
    let bare = |byte: &u8| byte.wrapping_sub(HIDDEN_BY);
    let first: Vec<u8> = bytes.iter().take(MAX_HEADER).map(bare).collect();
    let hidden = !tagged(&bytes[..first.len()]) && tagged(&first);
    let bytes: Cow<'_, [u8]> = if hidden {
        Cow::Owned(bytes.iter().map(bare).collect())
    } else {
        Cow::Borrowed(bytes)
    };
    let start = &bytes[..bytes.len().min(MAX_HEADER)];
    let Some(end) = start.windows(2).position(|pair| pair == [0x1a, 0]) else {
        return Err(if tagged(start) {
            KapError::CutShort
        } else {
            KapError::NotAChart
        });
    };
    let mut kap = header(&records(&String::from_utf8_lossy(&bytes[..end])))?;
    let mut rest = bytes[end + 2..].iter();
    let bits = *rest.next().ok_or(KapError::CutShort)?;
    if !(1..=7).contains(&bits) {
        return Err(KapError::CutShort);
    }
    // Every row takes at least its number and its end, so a short file cannot ask for a large
    // picture.
    if rest.len() < 2 * kap.height as usize {
        return Err(KapError::CutShort);
    }
    let width = kap.width as usize;
    let mut pixels = vec![0; width * kap.height as usize];
    for line in pixels.chunks_mut(width) {
        row(&mut rest, bits, line).ok_or(KapError::CutShort)?;
    }
    kap.pixels = pixels;
    Ok(kap)
}
