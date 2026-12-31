//! The drawing instructions of S-100 Part 9a: `Name:parameters;Name:parameters`.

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
    /// The viewing group.
    pub viewing_group: i32,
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

/// Something to draw on the geometry of a feature.
#[derive(Debug, Clone, PartialEq)]
pub enum Draw {
    /// The area filled with a colour, with how transparent it is from 0 to 1.
    Fill(Place, String, f64),
    /// The line, or the outline, stroked.
    Line(Place, LineStyle),
    /// Edges that the rules name, stroked.
    Edges(Place, LineStyle, Vec<u32>),
}

/// What the instructions of one feature say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Read {
    /// What is drawn, in the order of the instructions.
    pub draws: Vec<Draw>,
    /// How many drawing instructions of each name are not drawn. Instructions that only set
    /// how a later one draws are not counted.
    pub left_out: BTreeMap<String, usize>,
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
    for instruction in text.split(';').filter(|one| !one.is_empty()) {
        let (name, rest) = instruction.split_once(':').unwrap_or((instruction, ""));
        let mut parts = rest.split(',');
        let done = match name {
            "ViewingGroup" => set(&mut place.viewing_group, parts.next()),
            "DrawingPriority" => set(&mut place.priority, parts.next()),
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
                Some(style) if rest == SIMPLE && !elsewhere => {
                    read.draws.push(if named.is_empty() {
                        Draw::Line(place, style.clone())
                    } else {
                        Draw::Edges(place, style.clone(), named.clone())
                    });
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
            "AugmentedRay" | "AugmentedPath" | "ArcByRadius" => {
                elsewhere = true;
                true
            }
            "ClearGeometry" => {
                named.clear();
                elsewhere = false;
                true
            }
            "PointInstruction" | "TextInstruction" | "AreaFillReference" | "PixmapFill"
            | "SymbolFill" | "HatchFill" | "CoverageFill" => false,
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
/// `Dash` when the line is dashed. Any other style is a named one, which is not drawn.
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
