//! A picture of a chart cell, drawn by the IHO portrayal rules (SPEC-0270).

use crate::{TimeRefused, When};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use geodesy::Distance;

use crate::{Area, ChartQueryError};

/// The narrowest picture, in pixels.
pub const MIN_PICTURE_PIXELS: u32 = 16;

/// The widest and the highest picture, in pixels.
pub const MAX_PICTURE_PIXELS: u32 = 4096;

/// The colours a picture is drawn in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Palette {
    /// For daylight.
    #[default]
    Day,
    /// For dusk.
    Dusk,
    /// For the night.
    Night,
}

/// A part of a chart picture that can be left out (SPEC-0278).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartLayer {
    /// Depth figures.
    Soundings,
    /// Light flares and sectors.
    Lights,
    /// The legs, arcs and rings of lights; the lights stay.
    LightSectors,
    /// The boxes that say there is more to read.
    Information,
    /// Restricted areas and submarine transit lanes.
    RestrictedAreas,
    /// Caution areas.
    CautionAreas,
    /// The pattern over water shallower than the safety contour; left out unless asked.
    ShallowPattern,
    /// How well the depths are surveyed; left out unless asked.
    DataQuality,
    /// The text that the catalogue calls important (SPEC-0321).
    ImportantText,
    /// Names of places and aids to navigation (SPEC-0321).
    Names,
    /// What a light shows (SPEC-0321).
    LightDescriptions,
    /// The rest of the text (SPEC-0321).
    OtherText,
    /// The depths written on depth contours (SPEC-0321).
    ContourLabels,
}

/// How much of a chart is shown: the display modes of the portrayal catalogue (SPEC-0321).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum DisplayCategory {
    /// What is always on display.
    Base,
    /// An ECDIS's default display.
    Standard,
    /// Everything.
    #[default]
    All,
}

/// The most cells in one picture.
pub const MAX_PICTURE_CELLS: usize = 16;

/// What picture is asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartPictureRequest {
    /// The installed cells to draw, one or more. Where two cover a place, the more detailed is
    /// seen.
    pub cells: Vec<String>,
    /// The IHO portrayal catalogue: the directory that holds `portrayal_catalogue.xml`, `Rules`
    /// and `ColorProfiles`.
    pub catalogue: PathBuf,
    /// What the picture shows; the box of the cell's features when not given.
    pub area: Option<Area>,
    /// Its width in pixels. The height follows from the area.
    pub width: u32,
    /// The colours.
    pub palette: Palette,
    /// Water shallower than this is coloured as unsafe; the catalogue's when not given.
    pub safety_contour: Option<Distance>,
    /// The depth that soundings are marked against; the catalogue's when not given.
    pub safety_depth: Option<Distance>,
    /// The shallow contour of four shades; the catalogue's when not given.
    pub shallow_contour: Option<Distance>,
    /// The deep contour of four shades; the catalogue's when not given.
    pub deep_contour: Option<Distance>,
    /// Four depth shades instead of two; the catalogue's when not given.
    pub four_shades: Option<bool>,
    /// The time the picture is of: features outside their dates are left out (SPEC-0297). The
    /// engine takes the current time when not given.
    pub at: Option<When>,
    /// The last day of a range that starts with `at`: a feature there on any day of it is drawn
    /// (SPEC-0297). None, or a day before `at`, is that one day.
    pub until: Option<When>,
    /// The stream to draw over the chart; none when not given.
    pub currents: Option<ChartCurrents>,
    /// What is left out of the chart. A new request leaves out the two overlays that the
    /// catalogue has off until a navigator selects them.
    pub hidden: Vec<ChartLayer>,
    /// The display category (SPEC-0321).
    pub category: DisplayCategory,
    /// Plain boundaries of areas, or symbolized ones; the catalogue's when not given.
    pub plain_boundaries: Option<bool>,
    /// Simplified point symbols, or those of paper charts; the catalogue's when not given.
    pub simplified_symbols: Option<bool>,
    /// The lines of light sectors drawn to the light's range; the catalogue's when not given.
    pub full_light_lines: Option<bool>,
    /// Isolated dangers marked in shallow water too; the catalogue's when not given.
    pub shallow_water_dangers: Option<bool>,
}

/// The stream of one time, drawn as arrows (SPEC-0277).
#[derive(Debug, Clone, PartialEq)]
pub struct ChartCurrents {
    /// The S-111 portrayal catalogue: the directory that holds `portrayal_catalogue.xml`,
    /// `ColorProfiles` and `Symbols`.
    pub catalogue: PathBuf,
    /// The time.
    pub at: When,
}

impl ChartPictureRequest {
    /// A picture of a whole cell (add more to [`Self::cells`]), 1024 pixels wide, in day colours.
    #[must_use]
    pub fn new(cell: impl Into<String>, catalogue: impl Into<PathBuf>) -> Self {
        Self {
            cells: vec![cell.into()],
            catalogue: catalogue.into(),
            area: None,
            width: 1024,
            palette: Palette::Day,
            safety_contour: None,
            safety_depth: None,
            shallow_contour: None,
            deep_contour: None,
            four_shades: None,
            at: None,
            until: None,
            currents: None,
            hidden: vec![ChartLayer::ShallowPattern, ChartLayer::DataQuality],
            category: DisplayCategory::All,
            plain_boundaries: None,
            simplified_symbols: None,
            full_light_lines: None,
            shallow_water_dangers: None,
        }
    }
}

/// One shape of a picture, in pixels from its north-west corner (SPEC-0282).
#[derive(Debug, Clone, PartialEq)]
pub enum PictureShape {
    /// The places inside an odd number of the rings.
    Fill {
        /// The rings; each closes on itself.
        rings: Vec<Vec<(f64, f64)>>,
        /// Red, green and blue.
        colour: [u8; 3],
        /// How much of the colour covers what is under it, from 0 to 1.
        cover: f64,
        /// Whether its edges may be softened: not where an area is cut into pieces.
        soft: bool,
    },
    /// Straight lines with round ends.
    Stroke {
        /// Each from one end to the other.
        segments: Vec<[(f64, f64); 2]>,
        /// The width, in pixels.
        width: f64,
        /// Red, green and blue.
        colour: [u8; 3],
    },
    /// Shapes repeated at places, inside rings only (SPEC-0284).
    Pattern {
        /// Where it is drawn: inside an odd number of these.
        rings: Vec<Vec<(f64, f64)>>,
        /// One repeat, about its place; no text or pattern among them.
        tile: Vec<PictureShape>,
        /// Where the repeats are.
        places: Vec<(f64, f64)>,
    },
    /// A line of text (SPEC-0289).
    Text {
        /// The place it is aligned to.
        at: (f64, f64),
        /// What it says.
        text: String,
        /// The size of its font, in pixels.
        size: f64,
        /// Red, green and blue.
        colour: [u8; 3],
        /// How it lies across its place.
        across: TextAcross,
        /// How it lies down from its place.
        down: TextDown,
        /// Its face (SPEC-0298).
        face: TextFace,
        /// How far it is turned about `at`, in degrees clockwise (SPEC-0298).
        turn: f64,
    },
}

/// The face of a text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TextFace {
    /// Upright, of regular weight.
    #[default]
    Regular,
    /// Slanted.
    Italic,
    /// Upright and light.
    Light,
}

/// Which part of a text is at its place, across.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TextAcross {
    /// Its start: the text runs to the right.
    #[default]
    Start,
    /// Its middle.
    Centre,
    /// Its end.
    End,
}

/// Which part of a text is at its place, down.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TextDown {
    /// Its top: the text hangs below.
    Top,
    /// Its middle.
    Centre,
    /// Its foot: the text stands on the place.
    #[default]
    Bottom,
}

/// A picture as what is to be drawn, and what it leaves out. It is not for navigation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChartPicture {
    /// The colour where nothing is drawn.
    pub background: [u8; 3],
    /// What is drawn, each over those before it.
    pub shapes: Vec<PictureShape>,
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// How many features have something in the picture.
    pub features_drawn: usize,
    /// How many features the rules could not portray.
    pub rules_failed: usize,
    /// How many drawing instructions of each kind were not drawn; under `ScaleMinimum`, how many
    /// features were left out as not meant for so small a scale.
    pub left_out: BTreeMap<String, usize>,
    /// How many times the chart seen at the middle of the picture is enlarged beyond the scale
    /// it was made for (SPEC-0299); none when it is not, or that cannot be told.
    pub overscale: Option<f64>,
    /// Whether the days whose features are shown are other than today alone (SPEC-0297): S-98
    /// asks a display to say that it is not of now.
    pub other_day: bool,
    /// How many current arrows were drawn.
    pub arrows: usize,
    /// When the forecasts of those arrows were issued, earliest first, in milliseconds since
    /// 1970 UTC. The picture itself does not say it.
    pub issued: Vec<i64>,
}

/// Why there is no picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChartPictureError {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
    /// No cell of that name is installed.
    UnknownCell(String),
    /// The area has no extent, or the size or the number of cells is out of range.
    Size,
    /// The catalogue cannot be read, and why.
    Catalogue(String),
    /// The rules failed, went on too long or asked for too much, and why.
    Rules(String),
    /// The chart store cannot be read.
    Store(ChartQueryError),
    /// The forecasts cannot be read, and why.
    Forecast(String),
}

impl fmt::Display for ChartPictureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Time(why) => why.fmt(f),
            Self::UnknownCell(name) => write!(f, "no chart {name} is installed"),
            Self::Size => f.write_str("the area, the size or the number of cells is out of range"),
            Self::Catalogue(why) => write!(f, "portrayal catalogue: {why}"),
            Self::Rules(why) => write!(f, "portrayal rules: {why}"),
            Self::Store(why) => why.fmt(f),
            Self::Forecast(why) => write!(f, "forecasts: {why}"),
        }
    }
}

impl std::error::Error for ChartPictureError {}

/// Drawing pictures of the installed charts.
pub trait ChartPictures {
    /// Draws one installed cell. Nothing is saved and no chart is compiled again.
    ///
    /// # Errors
    ///
    /// See [`ChartPictureError`].
    fn draw_chart(&self, request: &ChartPictureRequest) -> Result<ChartPicture, ChartPictureError>;
}
