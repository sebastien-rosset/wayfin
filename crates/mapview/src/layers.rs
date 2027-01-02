//! The time zone and the day and night layers as drawing data and words (SPEC-0318).

use engine_api::{
    ChartPicture, Daylight, LightArea, Palette, PictureShape, Position, SunEventKind, TextAcross,
    TextDown, TextFace, ZoneChange, ZoneLabel, ZoneMap, offset_label, utc_text,
};

use crate::Camera;
use crate::draw::placed;

/// The sizes of the words, in points.
const TIME: f64 = 15.0;
const SMALL: f64 = 11.0;
/// How much of the sea's tint and of each darker light covers what is under it.
const SEA: f64 = 0.08;
const SHADE: f64 = 0.13;
/// The places across and down the screen at which the light is looked for.
const LOOKS: u32 = 8;

struct Colours {
    line: [u8; 3],
    sea: [u8; 3],
    dark: [u8; 3],
    boundary: [u8; 3],
    words: [u8; 3],
}

fn colours(palette: Palette) -> Colours {
    match palette {
        Palette::Day => Colours {
            line: [123, 63, 152],
            sea: [90, 60, 140],
            dark: [16, 24, 64],
            boundary: [70, 60, 120],
            words: [60, 30, 80],
        },
        Palette::Dusk => Colours {
            line: [190, 150, 215],
            sea: [150, 130, 190],
            dark: [4, 6, 24],
            boundary: [170, 165, 215],
            words: [230, 220, 240],
        },
        Palette::Night => Colours {
            line: [90, 45, 45],
            sea: [50, 20, 20],
            dark: [0, 0, 0],
            boundary: [80, 45, 35],
            words: [130, 80, 60],
        },
    }
}

/// The parts of the screen where a line is, as pairs of points, on each turn of the world.
fn segments(line: &[Position], camera: &Camera) -> Vec<[(f64, f64); 2]> {
    let (width, height) = camera.screen_size();
    let (width, height) = (f64::from(width), f64::from(height));
    let mut found = Vec::new();
    // A line crosses no meridian of 180°, so it is projected as a ring is.
    for points in placed(std::slice::from_ref(&line.to_vec()), camera) {
        for pair in points.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let seen = a.0.max(b.0) >= 0.0
                && a.0.min(b.0) <= width
                && a.1.max(b.1) >= 0.0
                && a.1.min(b.1) <= height;
            if seen {
                found.push([a, b]);
            }
        }
    }
    found
}

fn text(at: (f64, f64), text: &str, size: f64, colour: [u8; 3], down: TextDown) -> PictureShape {
    PictureShape::Text {
        at,
        text: text.to_owned(),
        size,
        colour,
        across: TextAcross::Centre,
        down,
        face: TextFace::Regular,
        turn: 0.0,
    }
}

fn on_screen(camera: &Camera, at: (f64, f64)) -> bool {
    let (width, height) = camera.screen_size();
    (0.0..=f64::from(width)).contains(&at.0) && (0.0..=f64::from(height)).contains(&at.1)
}

/// Hours and minutes of a clock, as milliseconds since 1970 of that clock.
fn clock_time(millis: i64) -> String {
    let minutes = millis.div_euclid(60_000).rem_euclid(1_440);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The day of the month and the month of a clock.
fn clock_date(millis: i64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let text = utc_text(millis);
    let part =
        |range: std::ops::Range<usize>| text.get(range).and_then(|s| s.parse::<usize>().ok());
    match (part(5..7), part(8..10)) {
        (Some(month), Some(day)) => {
            let month = MONTHS.get(month.wrapping_sub(1)).copied().unwrap_or("");
            format!("{day} {month}")
        }
        _ => String::new(),
    }
}

fn local(at: i64, offset: i32) -> i64 {
    at.saturating_add(i64::from(offset) * 1000)
}

/// The words of one label of the zone map.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneWords {
    /// Where they are written.
    pub at: Position,
    /// The time there.
    pub time: String,
    /// The offset and the difference from the boat's clock.
    pub offset: String,
}

/// The difference of an offset from the boat's clock, in words.
#[must_use]
pub fn difference(offset: i32, clock: i32) -> String {
    let minutes = offset.saturating_sub(clock) / 60;
    let sign = if minutes < 0 { '−' } else { '+' };
    let (hours, rest) = (minutes.unsigned_abs() / 60, minutes.unsigned_abs() % 60);
    match (hours, rest) {
        (0, 0) => "as the boat".to_owned(),
        (_, 0) => format!("{sign}{hours} h"),
        _ => format!("{sign}{hours}:{rest:02}"),
    }
}

/// The words of a label; `at` is the instant, `clock` the boat's offset.
#[must_use]
pub fn words(label: &ZoneLabel, at: i64, clock: i32) -> ZoneWords {
    ZoneWords {
        at: label.at,
        time: clock_time(local(at, label.offset)),
        offset: format!(
            "{} · {}",
            offset_label(label.offset),
            difference(label.offset, clock)
        ),
    }
}

/// The shapes of the time zone layer.
#[must_use]
pub fn zone_shapes(
    camera: &Camera,
    map: &ZoneMap,
    words: &[ZoneWords],
    names: &[(f64, f64)],
    palette: Palette,
    scale: f64,
) -> Vec<PictureShape> {
    let colours = colours(palette);
    let mut shapes = Vec::new();
    for polygon in &map.sea {
        let rings = placed(polygon, camera);
        if !rings.is_empty() {
            shapes.push(PictureShape::Fill {
                rings,
                colour: colours.sea,
                cover: SEA,
                soft: false,
            });
        }
    }
    let lines: Vec<_> = map
        .lines
        .iter()
        .flat_map(|line| segments(line, camera))
        .collect();
    if !lines.is_empty() {
        shapes.push(PictureShape::Stroke {
            segments: lines,
            width: 1.5 * scale,
            colour: colours.line,
        });
    }
    // The middle of each label written, and of each name of the map: none lies on another. A
    // label that would is moved down or up.
    let mut taken: Vec<(f64, f64)> = names.to_vec();
    for words in words {
        let here = camera.screen(words.at);
        let free = [0.0, 36.0, -36.0, 72.0, -72.0]
            .into_iter()
            .map(|down| (here.0, here.1 + down * scale))
            .find(|at| {
                taken.iter().all(|other| {
                    (at.0 - other.0).abs() >= 90.0 * scale || (at.1 - other.1).abs() >= 30.0 * scale
                })
            });
        if let Some(at) = free
            && on_screen(camera, at)
        {
            taken.push(at);
            let (size, small) = (TIME * scale, SMALL * scale);
            shapes.push(text(at, &words.time, size, colours.words, TextDown::Bottom));
            shapes.push(text(at, &words.offset, small, colours.words, TextDown::Top));
        }
    }
    shapes
}

/// The note when no line is in view.
#[must_use]
pub fn everywhere(camera: &Camera, map: &ZoneMap) -> Option<String> {
    let offset = map.labels.first()?.offset;
    let one = map.labels.iter().all(|label| label.offset == offset)
        && map
            .lines
            .iter()
            .all(|line| segments(line, camera).is_empty());
    one.then(|| format!("{} everywhere in view", offset_label(offset)))
}

/// The shapes of the day and night layer.
#[must_use]
pub fn light_shapes(
    camera: &Camera,
    areas: &[LightArea],
    palette: Palette,
    scale: f64,
) -> Vec<PictureShape> {
    let colours = colours(palette);
    let mut shapes = Vec::new();
    for area in areas {
        let rings = placed(&area.rings, camera);
        if !rings.is_empty() {
            shapes.push(PictureShape::Fill {
                rings,
                colour: colours.dark,
                cover: SHADE,
                soft: false,
            });
        }
    }
    let mut names = Vec::new();
    // Each boundary's name at its own height of the screen, so that they do not lie together.
    let mut share = 0.25;
    for area in areas {
        for (lines, name) in [(&area.dusk, "dusk"), (&area.dawn, "dawn")] {
            let found: Vec<_> = lines
                .iter()
                .flat_map(|line| segments(line, camera))
                .collect();
            let wanted = f64::from(camera.screen_size().1) * share;
            let middle = found
                .iter()
                .map(|segment| segment[0])
                .filter(|&at| on_screen(camera, at))
                .min_by(|a, b| (a.1 - wanted).abs().total_cmp(&(b.1 - wanted).abs()));
            if let Some(at) = middle {
                names.push(text(
                    at,
                    name,
                    SMALL * scale,
                    colours.words,
                    TextDown::Centre,
                ));
            }
            if !found.is_empty() {
                shapes.push(PictureShape::Stroke {
                    segments: found,
                    width: scale,
                    colour: colours.boundary,
                });
            }
        }
        share += 0.15;
    }
    shapes.extend(names);
    shapes
}

/// Whether a point of the screen is inside an odd number of rings.
fn inside(rings: &[Vec<(f64, f64)>], at: (f64, f64)) -> bool {
    let mut inside = false;
    for ring in rings {
        for pair in ring.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            if (a.1 > at.1) != (b.1 > at.1) && at.0 < a.0 + (b.0 - a.0) * (at.1 - a.1) / (b.1 - a.1)
            {
                inside = !inside;
            }
        }
    }
    inside
}

/// Whether nothing on the screen is darker than day.
#[must_use]
pub fn all_day(camera: &Camera, areas: &[LightArea]) -> bool {
    let Some(first) = areas.first() else {
        return true;
    };
    let rings = placed(&first.rings, camera);
    let (width, height) = camera.screen_size();
    let lined = [&first.dusk, &first.dawn]
        .iter()
        .flat_map(|lines| lines.iter())
        .any(|line| !segments(line, camera).is_empty());
    let dark = (0..=LOOKS).any(|row| {
        (0..=LOOKS).any(|column| {
            let at = (
                f64::from(width) * f64::from(column) / f64::from(LOOKS),
                f64::from(height) * f64::from(row) / f64::from(LOOKS),
            );
            inside(&rings, at)
        })
    });
    !(lined || dark)
}

/// Where the words of a picture are.
#[must_use]
pub fn written(picture: &ChartPicture) -> Vec<(f64, f64)> {
    picture
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            PictureShape::Text { at, .. } => Some(*at),
            _ => None,
        })
        .collect()
}

/// Puts the shapes of the layers over the land and water of a picture and under its names.
pub fn put_over(picture: &mut ChartPicture, shapes: Vec<PictureShape>) {
    let names = picture
        .shapes
        .iter()
        .position(|shape| matches!(shape, PictureShape::Text { .. }))
        .unwrap_or(picture.shapes.len());
    picture.shapes.splice(names..names, shapes);
}

/// The lines of the card of a place with the time zone layer on.
#[must_use]
pub fn zone_card(
    zone: &str,
    at: i64,
    offset: i32,
    clock: i32,
    change: Option<ZoneChange>,
) -> Vec<String> {
    // The names of the nautical zones count the other way from their offsets.
    let zone = if zone.starts_with("Etc/") {
        "Open sea, nautical zone"
    } else {
        zone
    };
    let mut lines = vec![
        zone.to_owned(),
        format!(
            "{} · {} · {}",
            clock_time(local(at, offset)),
            offset_label(offset),
            difference(offset, clock)
        ),
    ];
    if let Some(change) = change {
        let then = local(change.time, change.before);
        lines.push(format!(
            "Changes to {} on {} at {}",
            offset_label(change.after),
            clock_date(then),
            clock_time(then)
        ));
    }
    lines
}

/// The lines of the card of a place with the day and night layer on, seen at the instant `at` on
/// a clock `offset` ahead. The next change has the clock's offset at its own time.
#[must_use]
pub fn light_card(
    light: Daylight,
    at: i64,
    offset: i32,
    next: Option<(SunEventKind, i64, i32)>,
) -> Vec<String> {
    let light = match light {
        Daylight::Day => "Day",
        Daylight::CivilTwilight => "Civil twilight",
        Daylight::NauticalTwilight => "Nautical twilight",
        Daylight::AstronomicalTwilight => "Astronomical twilight",
        Daylight::Night => "Night",
    };
    let mut lines = vec![light.to_owned()];
    if let Some((kind, time, then)) = next {
        let kind = match kind {
            SunEventKind::AstronomicalDawn => "Astronomical dawn",
            SunEventKind::NauticalDawn => "Nautical dawn",
            SunEventKind::CivilDawn => "Civil dawn",
            SunEventKind::Sunrise => "Sunrise",
            SunEventKind::Sunset => "Sunset",
            SunEventKind::CivilDusk => "Civil dusk",
            SunEventKind::NauticalDusk => "Nautical dusk",
            SunEventKind::AstronomicalDusk => "Astronomical dusk",
        };
        let (now, then) = (local(at, offset), local(time, then));
        let mut line = format!("{kind} at {}", clock_time(then));
        if clock_date(now) != clock_date(then) {
            line.push_str(&format!(" on {}", clock_date(then)));
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests;
