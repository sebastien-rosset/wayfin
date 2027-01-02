//! The drawing instructions of S-100 Part 9a: `Name:parameters;Name:parameters`.

use engine_api::{ChartLayer, TextAcross, TextDown, TextFace};

use super::augmented::{self, Augmented};
use std::collections::BTreeMap;

/// The plane a drawing is in: under or over a radar picture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Plane {
    /// Under radar, drawn first.
    #[default]
    UnderRadar,
    /// Over radar.
    OverRadar,
}

/// Where a drawing belongs among the others, and who may hide it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Place {
    /// The display plane.
    pub plane: Plane,
    /// The drawing priority: higher lies over lower.
    pub priority: i32,
    /// The viewing group, the first when it names several.
    pub viewing_group: i32,
    /// The layers its viewing groups are of, a bit each (SPEC-0278).
    pub layers: u16,
    /// Its viewing groups, for the display category (SPEC-0321); nothing is 0.
    pub groups: [i32; GROUPS],
}

/// The most viewing groups of a drawing that are kept.
pub const GROUPS: usize = 4;

/// The bit of a layer in [`Place::layers`].
#[must_use]
pub fn bit(layer: ChartLayer) -> u16 {
    1 << layer as u16
}

/// The bit of the layer that a viewing group is of; none for most.
fn layer_of(group: &str) -> u16 {
    match group {
        "33010" => bit(ChartLayer::Soundings),
        "27070" => bit(ChartLayer::Lights),
        "90020" | "90021" | "90022" => bit(ChartLayer::Information),
        "26010" | "26040" => bit(ChartLayer::RestrictedAreas),
        "26150" => bit(ChartLayer::CautionAreas),
        "90000" => bit(ChartLayer::ShallowPattern),
        "90010" => bit(ChartLayer::DataQuality),
        "90030" | "90031" => bit(ChartLayer::ContourLabels),
        "11" => bit(ChartLayer::ImportantText),
        "21" | "26" | "29" => bit(ChartLayer::Names),
        "23" => bit(ChartLayer::LightDescriptions),
        "24" | "25" | "27" | "28" | "30" | "32" => bit(ChartLayer::OtherText),
        _ => 0,
    }
}

/// How a simple line is stroked.
#[derive(Debug, Clone, PartialEq)]
pub struct LineStyle {
    /// The length of a dash and of the dash with its gap, in millimetres; none is solid.
    pub dash: Option<(f64, f64)>,
    /// Its width in millimetres.
    pub width: f64,
    /// Its colour token.
    pub colour: String,
}

/// A point symbol and how it is placed.
#[derive(Debug, Clone, PartialEq)]
pub struct Symbol {
    /// Its name in the catalogue.
    pub name: String,
    /// The position the rules give, as longitude and latitude; none is the feature's own.
    pub at: Option<(f64, f64)>,
    /// How far from there, in millimetres to the right and up.
    pub offset: (f64, f64),
    /// Degrees clockwise: from up, or from the direction of the line when `along`.
    pub rotation: f64,
    /// Whether the rotation is from the direction of the line the symbol is on.
    pub along: bool,
    /// How many times its size.
    pub scale: f64,
    /// Where on a line it goes, from 0 at its start to 1 at its end.
    pub place: f64,
}

/// A text and how it is placed.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    /// What it says.
    pub text: String,
    /// The position the rules give, as longitude and latitude; none is the feature's own.
    pub at: Option<(f64, f64)>,
    /// The ray from there at whose end it goes.
    pub ray: Option<Augmented>,
    /// How far from there, in millimetres to the right and up.
    pub offset: (f64, f64),
    /// The size of its font, in points.
    pub size: f64,
    /// Its colour token.
    pub colour: String,
    /// How it lies across its place.
    pub across: TextAcross,
    /// How it lies down from its place.
    pub down: TextDown,
    /// Its face.
    pub face: TextFace,
    /// Degrees clockwise about its place.
    pub turn: f64,
}

/// How the rules have set the text that follows.
#[derive(Debug, Clone)]
struct Lettering {
    size: f64,
    colour: String,
    across: TextAcross,
    down: TextDown,
    /// Millimetres up, beyond the offset.
    up: f64,
    italic: bool,
    light: bool,
}

impl Default for Lettering {
    fn default() -> Self {
        Self {
            size: 10.0,
            colour: "CHBLK".to_owned(),
            across: TextAcross::Start,
            down: TextDown::Bottom,
            up: 0.0,
            italic: false,
            light: false,
        }
    }
}

/// The most dates and seasons of one feature.
const MAX_PERIODS: usize = 64;

/// The most characters of one text.
const MAX_TEXT: usize = 256;

/// A text as `EncodeDEFString` of the rules writes it.
fn decoded(text: &str) -> String {
    text.replace("&s", ";")
        .replace("&c", ":")
        .replace("&m", ",")
        .replace("&a", "&")
        .chars()
        .take(MAX_TEXT)
        .collect()
}

/// What the rules have set for the symbols that follow.
#[derive(Debug, Clone, Copy)]
struct Transform {
    offset: (f64, f64),
    rotation: f64,
    along: bool,
    scale: f64,
    place: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            offset: (0.0, 0.0),
            rotation: 0.0,
            along: false,
            scale: 1.0,
            place: 0.5,
        }
    }
}

/// Something to draw on the geometry of a feature.
#[derive(Debug, Clone, PartialEq)]
pub enum Draw {
    /// The area filled with a colour, with how transparent it is from 0 to 1.
    Fill(Place, String, f64),
    /// The line, or the outline, stroked.
    Line(Place, LineStyle),
    /// Edges that the rules name, stroked.
    Edges(Place, LineStyle, Vec<u32>),
    /// A point symbol.
    Symbol(Place, Symbol),
    /// The line, the outline or the named edges, drawn in a line style of the catalogue.
    Styled(Place, String, Vec<u32>),
    /// A line that is not part of the chart, about the point of the feature (SPEC-0279).
    Augmented(Place, LineStyle, Vec<Augmented>),
    /// The area filled with a pattern of the catalogue (SPEC-0284).
    Pattern(Place, String),
    /// A text (SPEC-0289).
    Text(Place, Label),
}

/// A date as a chart writes it (`S100_TruncatedDate`): the parts it does not say are none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ChartDate {
    year: Option<u16>,
    month: Option<u8>,
    day: Option<u8>,
}

/// `YYYYMMDD`, `--MMDD` or a shorter form of either, with dashes for what is not said; none for
/// anything else, or for nothing said.
fn chart_date(text: &str) -> Option<ChartDate> {
    // S-100 writes a date with no year as `----MMDD`, and ISO 8601 as `--MMDD`.
    let (year, rest) = match (text.strip_prefix("----"), text.strip_prefix("--")) {
        (Some(rest), _) | (None, Some(rest)) => (None, rest),
        (None, None) => (Some(digits(text.get(..4)?)?), text.get(4..)?),
    };
    let part = |from: usize| -> Option<Option<u16>> {
        match rest.get(from..from + 2) {
            None if rest.len() <= from => Some(None),
            Some("--") => Some(None),
            Some(two) => digits(two).map(Some),
            None => None,
        }
    };
    let month = part(0)?.map(u8::try_from).transpose().ok()?;
    let day = part(2)?.map(u8::try_from).transpose().ok()?;
    let sound = rest.len() <= 4
        && month.is_none_or(|month| (1..=12).contains(&month))
        && day.is_none_or(|day| (1..=31).contains(&day))
        && (year.is_some() || month.is_some());
    sound.then_some(ChartDate { year, month, day })
}

fn digits(text: &str) -> Option<u16> {
    let all = text.bytes().all(|byte| byte.is_ascii_digit());
    (all && !text.is_empty()).then(|| text.parse().ok())?
}

/// The days that a `Date` instruction names, from its start to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    start: Option<ChartDate>,
    end: Option<ChartDate>,
}

impl Period {
    /// Whether it returns every year.
    fn yearly(self) -> bool {
        [self.start, self.end]
            .iter()
            .flatten()
            .all(|date| date.year.is_none())
    }

    fn holds(self, year: u16, month: u8, day: u8) -> bool {
        let year = if self.yearly() { 0 } else { year };
        // What a date does not say is the earliest of a start and the latest of an end.
        let from = self.start.map(|at| {
            let year = at.year.unwrap_or(0);
            (year, at.month.unwrap_or(1), at.day.unwrap_or(1))
        });
        let to = self.end.map(|at| {
            let year = at.year.unwrap_or(0);
            (year, at.month.unwrap_or(12), at.day.unwrap_or(31))
        });
        let today = (year, month, day);
        let after = from.is_none_or(|from| today >= from);
        let before = to.is_none_or(|to| today <= to);
        match (from, to) {
            // A season over the new year.
            (Some(from), Some(to)) if self.yearly() && from > to => after || before,
            _ => after && before,
        }
    }
}

/// What the instructions of one feature say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    /// What is drawn, in the order of the instructions.
    pub draws: Vec<Draw>,
    /// The smallest scale at which the feature is meant to be read, as its denominator.
    pub scale_minimum: Option<f64>,
    /// The dates and seasons of the feature.
    pub dates: Vec<Period>,
    /// How many drawing instructions of each name are not drawn. Instructions that only set
    /// how a later one draws are not counted.
    pub left_out: BTreeMap<String, usize>,
}

impl Read {
    /// Whether the feature is there on a day: within each of its fixed periods, and in one of its
    /// seasons if it has any (SPEC-0297).
    #[must_use]
    pub fn in_date(&self, year: u16, month: u8, day: u8) -> bool {
        let holds = |period: &Period| period.holds(year, month, day);
        let mut seasons = self.dates.iter().filter(|one| one.yearly()).peekable();
        let fixed = self.dates.iter().filter(|one| !one.yearly()).all(holds);
        fixed && (seasons.peek().is_none() || seasons.any(holds))
    }
}

/// The line style that the rules declare inline.
const SIMPLE: &str = "_simple_";

/// Reads instructions. A drawing instruction that cannot be drawn is counted by its name.
#[must_use]
pub fn read(text: &str) -> Read {
    let mut read = Read::default();
    let mut place = Place::default();
    let mut style: Option<LineStyle> = None;
    let mut dash: Option<f64> = None;
    // The geometry that lines are drawn on, when it is not the feature's own: edges that the
    // rules name, or something that cannot be drawn.
    let mut named = Vec::new();
    let mut elsewhere = false;
    // The position that symbols are drawn at, when the rules give one.
    let mut point = None;
    let mut transform = Transform::default();
    // The lines about the point of the feature that lines are drawn on instead, and the arcs
    // that wait for their path.
    let mut augmented: Vec<Augmented> = Vec::new();
    let mut arcs: Vec<Augmented> = Vec::new();
    let mut lettering = Lettering::default();
    for instruction in text.split(';').filter(|one| !one.is_empty()) {
        let (name, rest) = instruction.split_once(':').unwrap_or((instruction, ""));
        let mut parts = rest.split(',');
        let done = match name {
            "ViewingGroup" => {
                place.layers = rest.split(',').map(layer_of).fold(0, |all, one| all | one);
                let mut named = rest.split(',').filter_map(|one| one.parse().ok());
                place.groups = std::array::from_fn(|_| named.next().unwrap_or(0));
                set(&mut place.viewing_group, parts.next())
            }
            "DrawingPriority" => set(&mut place.priority, parts.next()),
            "ScaleMinimum" => {
                read.scale_minimum = number(rest).filter(|&scale| scale > 0.0);
                true
            }
            "Date" => {
                let (start, end) = rest.split_once(',').unwrap_or((rest, ""));
                let period = Period {
                    start: chart_date(start),
                    end: chart_date(end),
                };
                // Garbage on one side leaves the feature in.
                let sound = (start.is_empty() || period.start.is_some())
                    && (end.is_empty() || period.end.is_some())
                    && (period.start.is_some() || period.end.is_some());
                if sound && read.dates.len() < MAX_PERIODS {
                    read.dates.push(period);
                }
                true
            }
            "DisplayPlane" => {
                match rest {
                    "OverRadar" => place.plane = Plane::OverRadar,
                    _ => place.plane = Plane::UnderRadar,
                }
                true
            }
            "ColorFill" => {
                let colour = parts.next().filter(|colour| !colour.is_empty());
                let transparency = parts.next().map_or(Some(0.0), number);
                match (colour, transparency) {
                    (Some(colour), Some(transparency)) => {
                        let transparency = transparency.clamp(0.0, 1.0);
                        read.draws
                            .push(Draw::Fill(place, colour.to_owned(), transparency));
                        true
                    }
                    _ => false,
                }
            }
            "Dash" => {
                dash = rest.split_once(',').and_then(|(_, length)| number(length));
                true
            }
            "LineStyle" => {
                style = line_style(rest, dash.take());
                true
            }
            "LineInstruction" | "LineInstructionUnsuppressed" => match &style {
                Some(style) if rest == SIMPLE && !augmented.is_empty() => {
                    let figure = augmented.clone();
                    // Those of a light are its sectors.
                    let mut of = place;
                    if of.layers & bit(ChartLayer::Lights) != 0 {
                        of.layers |= bit(ChartLayer::LightSectors);
                    }
                    read.draws.push(Draw::Augmented(of, style.clone(), figure));
                    true
                }
                Some(style) if rest == SIMPLE && !elsewhere => {
                    read.draws.push(if named.is_empty() {
                        Draw::Line(place, style.clone())
                    } else {
                        Draw::Edges(place, style.clone(), named.clone())
                    });
                    true
                }
                _ if rest != SIMPLE && !rest.is_empty() && !elsewhere => {
                    let styles = rest.split(',').map(str::to_owned);
                    read.draws
                        .extend(styles.map(|style| Draw::Styled(place, style, named.clone())));
                    true
                }
                _ => false,
            },
            "SpatialReference" => {
                match edge(parts.next()) {
                    Some(edge) => named.push(edge),
                    None => elsewhere = true,
                }
                true
            }
            "AugmentedPoint" => {
                let crs = parts.next();
                match (parts.next().and_then(number), parts.next().and_then(number)) {
                    (Some(x), Some(y)) if crs == Some("GeographicCRS") => point = Some((x, y)),
                    _ => elsewhere = true,
                }
                true
            }
            "LocalOffset" => {
                let mut part = || parts.next().and_then(number).unwrap_or(0.0);
                transform.offset = (part(), part());
                true
            }
            "Rotation" => {
                transform.along = parts.next() == Some("LineCRS");
                transform.rotation = parts.next().and_then(number).unwrap_or(0.0);
                true
            }
            "ScaleFactor" => {
                let scale = number(rest).filter(|&scale| scale > 0.0 && scale <= 100.0);
                transform.scale = scale.unwrap_or(1.0);
                true
            }
            "LinePlacement" => {
                let relative = parts.next() == Some("Relative");
                let place = parts.next().and_then(number).filter(|_| relative);
                transform.place = place.unwrap_or(0.5).clamp(0.0, 1.0);
                true
            }
            "PointInstruction" if !elsewhere && !rest.is_empty() => {
                let symbol = Symbol {
                    name: rest.to_owned(),
                    at: point,
                    offset: transform.offset,
                    rotation: transform.rotation,
                    along: transform.along,
                    scale: transform.scale,
                    place: transform.place,
                };
                read.draws.push(Draw::Symbol(place, symbol));
                true
            }
            "FontSize" => {
                let size = number(rest).filter(|&size| size > 0.0 && size <= 100.0);
                lettering.size = size.unwrap_or(10.0);
                true
            }
            "FontColor" => {
                if let Some(colour) = parts.next() {
                    colour.clone_into(&mut lettering.colour);
                }
                true
            }
            "FontSlant" => {
                lettering.italic = rest == "Italics";
                true
            }
            "FontWeight" => {
                lettering.light = rest == "Light";
                true
            }
            "TextAlignHorizontal" => {
                lettering.across = match rest {
                    "Center" => TextAcross::Centre,
                    "End" => TextAcross::End,
                    _ => TextAcross::Start,
                };
                true
            }
            "TextAlignVertical" => {
                lettering.down = match rest {
                    "Top" => TextDown::Top,
                    "Center" => TextDown::Centre,
                    _ => TextDown::Bottom,
                };
                true
            }
            "TextVerticalOffset" => {
                lettering.up = number(rest).unwrap_or(0.0);
                true
            }
            "TextInstruction" => {
                // On geometry of its own, only the end of a ray is a place for a text.
                let ray = match augmented.as_slice() {
                    [ray @ Augmented::Ray { .. }] => Some(*ray),
                    _ => None,
                };
                let text = decoded(rest);
                let placed = (!elsewhere || ray.is_some()) && !text.is_empty();
                if placed {
                    let label = Label {
                        text,
                        at: point,
                        ray,
                        offset: (transform.offset.0, transform.offset.1 + lettering.up),
                        size: lettering.size,
                        colour: lettering.colour.clone(),
                        across: lettering.across,
                        down: lettering.down,
                        // Along a line is a rotation of symbols only.
                        turn: if transform.along {
                            0.0
                        } else {
                            transform.rotation
                        },
                        face: match (lettering.italic, lettering.light) {
                            (true, _) => TextFace::Italic,
                            (false, true) => TextFace::Light,
                            (false, false) => TextFace::Regular,
                        },
                    };
                    read.draws.push(Draw::Text(place, label));
                }
                placed
            }
            "AreaFillReference" if !elsewhere && !rest.is_empty() => {
                read.draws.push(Draw::Pattern(place, rest.to_owned()));
                true
            }
            // What follows is not drawn on the feature.
            "AugmentedRay" => {
                elsewhere = true;
                augmented = augmented::ray(rest).into_iter().collect();
                !augmented.is_empty()
            }
            "ArcByRadius" => {
                elsewhere = true;
                let arc = augmented::arc(rest).filter(|_| arcs.len() < augmented::MAX_ARCS);
                arc.inspect(|&arc| arcs.push(arc)).is_some()
            }
            "AugmentedPath" => {
                elsewhere = true;
                augmented = std::mem::take(&mut arcs);
                let read = augmented::path(rest);
                if !read {
                    augmented.clear();
                }
                read
            }
            "ClearGeometry" => {
                named.clear();
                augmented.clear();
                arcs.clear();
                elsewhere = false;
                point = None;
                true
            }
            "PointInstruction" | "AreaFillReference" | "PixmapFill" | "SymbolFill"
            | "HatchFill" | "CoverageFill" => false,
            // How a later instruction draws, or what it says of the feature.
            _ => true,
        };
        if !done {
            *read.left_out.entry(name.to_owned()).or_default() += 1;
        }
    }
    read
}

/// The number of the edge of a spatial reference to `Curve/eN`.
fn edge(id: Option<&str>) -> Option<u32> {
    id?.strip_prefix("Curve/e")?.parse().ok()
}

fn set(to: &mut i32, text: Option<&str>) -> bool {
    if let Some(number) = text.and_then(|text| text.parse().ok()) {
        *to = number;
    }
    true
}

fn number(text: &str) -> Option<f64> {
    text.parse().ok().filter(|number: &f64| number.is_finite())
}

/// `_simple_,interval,width,colour`, as `SimpleLineStyle` of the rules writes it, after its
/// `Dash` when the line is dashed. Any other style is named at the line instruction.
fn line_style(rest: &str, dash: Option<f64>) -> Option<LineStyle> {
    let mut parts = rest.split(',');
    if parts.next()? != SIMPLE {
        return None;
    }
    let (interval, width, colour) = (parts.next()?, parts.next()?, parts.next()?);
    let dash = dash
        .zip(number(interval))
        .filter(|&(length, interval)| length > 0.0 && interval > length);
    Some(LineStyle {
        dash,
        width: number(width).filter(|&width| width > 0.0 && width <= 100.0)?,
        colour: colour.to_owned(),
    })
}
