//! Notices about areas, routes, texts and signals for the traffic (SPEC-0070, group B).

use geodesy::{Angle, Position};

use super::{Application, Cursor, Lasting, Moment, Scale};

/// A notice about an area.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    /// The number that links a text, or a cancellation, to the notice of the same sender.
    pub linkage: u16,
    /// What it is about, 0 to 127; see [`notice_name`].
    pub kind: u8,
    /// When it starts, in UTC.
    pub start: Moment,
    /// How long it lasts, or that the notice is cancelled.
    pub lasting: Lasting,
    /// The shapes that make the area, and texts. A cancellation may have none.
    pub shapes: Vec<Shape>,
}

/// A part of an area, or a text. Lengths are in metres, and directions true.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// A circle, or a point when the radius is 0.
    Circle {
        /// The centre.
        center: Option<Position>,
        /// The radius.
        radius: f64,
    },
    /// A rectangle.
    Rectangle {
        /// Its south-west corner, before it is turned.
        corner: Option<Position>,
        /// Its side to the east.
        east: f64,
        /// Its side to the north.
        north: f64,
        /// How far it is turned, clockwise.
        turned: Option<Angle>,
    },
    /// A part of a circle.
    Sector {
        /// The centre.
        center: Option<Position>,
        /// The radius.
        radius: f64,
        /// Direction of its left side.
        left: Option<Angle>,
        /// Direction of its right side.
        right: Option<Angle>,
    },
    /// A line.
    Line(Path),
    /// A polygon, closed from its last point to the start.
    Polygon(Path),
    /// A text about the area.
    Text(Option<String>),
}

/// The points of a line or a polygon, each seen from the one before it.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    /// The first point: the centre of the circle before the first path.
    pub start: Option<Position>,
    /// True when the path goes on from the last point of the shape before it.
    pub continues: bool,
    /// From each point to the next, at most 4.
    pub steps: Vec<Step>,
}

/// From one point of a path to the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    /// Direction, true.
    pub direction: Option<Angle>,
    /// Distance in metres.
    pub distance: f64,
}

/// The notice that cancels another.
const CANCELS_NOTICE: u8 = 126;
/// Bits of a shape, and the most of them.
const SHAPE: usize = 87;
const MOST_SHAPES: usize = 10;

/// A notice about an area, 1/22 and 1/23.
pub(super) fn notice(c: &mut Cursor<'_>) -> Option<Application> {
    let linkage = c.word(10)?;
    let kind = c.byte(7)?;
    let start = c.month_day_time()?;
    let lasting = cancelled_if(kind == CANCELS_NOTICE, c.lasting(18)?);
    let shapes = unless_cancelled(shapes(c), lasting)?;
    Some(Application::Notice(Notice {
        linkage,
        kind,
        start,
        lasting,
        shapes,
    }))
}

fn cancelled_if(cancelled: bool, lasting: Lasting) -> Lasting {
    if cancelled {
        Lasting::Cancelled
    } else {
        lasting
    }
}

/// The parts of a message. A cancellation needs none, and stands also when they do not fit: a missed one
/// would leave a warning on the chart that is over.
fn unless_cancelled<T>(parts: Option<Vec<T>>, lasting: Lasting) -> Option<Vec<T>> {
    match lasting {
        Lasting::Cancelled => Some(parts.unwrap_or_default()),
        _ => parts,
    }
}

fn shapes(c: &mut Cursor<'_>) -> Option<Vec<Shape>> {
    let first = c.at;
    let mut shapes: Vec<Shape> = Vec::new();
    for index in 0..c.parts(SHAPE, MOST_SHAPES)? {
        c.at = first + index * SHAPE;
        let shape = shape(c, shapes.last())?;
        shapes.push(shape);
    }
    Some(shapes)
}

/// One shape. `before` is the shape before it, from which a line or a polygon starts.
fn shape(c: &mut Cursor<'_>, before: Option<&Shape>) -> Option<Shape> {
    let kind = c.byte(3)?;
    if kind == 5 {
        return Some(Shape::Text(c.text(14)?));
    }
    let scale = [1.0, 10.0, 100.0, 1000.0]
        .get(usize::from(c.byte(2)?))
        .copied()?;
    Some(match kind {
        0 => Shape::Circle {
            center: center(c)?,
            radius: length(c, 12, scale)?,
        },
        1 => Shape::Rectangle {
            corner: center(c)?,
            east: length(c, 8, scale)?,
            north: length(c, 8, scale)?,
            turned: c.direction()?,
        },
        2 => Shape::Sector {
            center: center(c)?,
            radius: length(c, 12, scale)?,
            left: c.direction()?,
            right: c.direction()?,
        },
        3 => {
            let (start, continues) = match before? {
                Shape::Circle { center, .. } => (*center, false),
                Shape::Line(path) => (path.start, true),
                _ => return None,
            };
            Shape::Line(path(c, scale, start, continues)?)
        }
        4 => {
            let (start, continues) = match before? {
                Shape::Circle { center, .. } => (*center, false),
                Shape::Polygon(path) => (path.start, true),
                _ => return None,
            };
            Shape::Polygon(path(c, scale, start, continues)?)
        }
        _ => return None,
    })
}

/// A position and three bits that say how many decimal places of it are good.
fn center(c: &mut Cursor<'_>) -> Option<Option<Position>> {
    let position = c.position()?;
    c.byte(3)?;
    Some(position)
}

fn length(c: &mut Cursor<'_>, len: usize, scale: f64) -> Option<f64> {
    Some(f64::from(c.word(len)?) * scale)
}

fn path(c: &mut Cursor<'_>, scale: f64, start: Option<Position>, continues: bool) -> Option<Path> {
    let mut steps = Vec::new();
    for _ in 0..4 {
        let half_degrees = c.word(10)?;
        let distance = length(c, 10, scale)?;
        // No distance is no point, and none comes after it.
        if distance == 0.0 {
            break;
        }
        steps.push(Step {
            direction: (half_degrees < 720)
                .then(|| Angle::from_degrees(f64::from(half_degrees) / 2.0)),
            distance,
        });
    }
    Some(Path {
        start,
        continues,
        steps,
    })
}

/// What a notice is about; `None` for a reserved number and for 127, undefined.
pub fn notice_name(kind: u8) -> Option<&'static str> {
    Some(match kind {
        0 => "caution: marine mammals habitat",
        1 => "caution: marine mammals in area, reduce speed",
        2 => "caution: marine mammals in area, stay clear",
        3 => "caution: marine mammals in area, report sightings",
        4 => "caution: protected habitat, reduce speed",
        5 => "caution: protected habitat, stay clear",
        6 => "caution: protected habitat, no fishing or anchoring",
        7 => "caution: derelicts (drifting objects)",
        8 => "caution: traffic congestion",
        9 => "caution: marine event",
        10 => "caution: divers down",
        11 => "caution: swim area",
        12 => "caution: dredge operations",
        13 => "caution: survey operations",
        14 => "caution: underwater operation",
        15 => "caution: seaplane operations",
        16 => "caution: fishery, nets in water",
        17 => "caution: cluster of fishing vessels",
        18 => "caution: fairway closed",
        19 => "caution: harbour closed",
        20 => "caution: risk, see the text",
        21 => "caution: underwater vehicle operation",
        23 => "caution: storm front (line squall)",
        24 => "caution: hazardous sea ice",
        25 => "caution: storm warning (storm cell or line of storms)",
        26 => "caution: high wind",
        27 => "caution: high waves",
        28 => "caution: restricted visibility (fog, rain, etc.)",
        29 => "caution: strong currents",
        30 => "caution: heavy icing",
        32 => "restricted: fishing prohibited",
        33 => "restricted: no anchoring",
        34 => "restricted: entry approval required prior to transit",
        35 => "restricted: entry prohibited",
        36 => "restricted: active military operations area",
        37 => "restricted: firing, danger area",
        38 => "restricted: drifting mines",
        40 => "anchorage: open",
        41 => "anchorage: closed",
        42 => "anchorage: prohibited",
        43 => "anchorage: deep draught",
        44 => "anchorage: shallow draught",
        45 => "anchorage: vessel transfer operations",
        56 => "security alert: level 1",
        57 => "security alert: level 2",
        58 => "security alert: level 3",
        64 => "distress: vessel disabled and adrift",
        65 => "distress: vessel sinking",
        66 => "distress: vessel abandoning ship",
        67 => "distress: vessel requests medical assistance",
        68 => "distress: vessel flooding",
        69 => "distress: vessel fire or explosion",
        70 => "distress: vessel grounding",
        71 => "distress: vessel collision",
        72 => "distress: vessel listing or capsizing",
        73 => "distress: vessel under assault",
        74 => "distress: person overboard",
        75 => "distress: search and rescue area",
        76 => "distress: pollution response area",
        80 => "instruction: contact the traffic centre here",
        81 => "instruction: contact the port administration here",
        82 => "instruction: do not proceed beyond this point",
        83 => "instruction: await instructions before proceeding beyond this point",
        84 => "instruction: proceed to this location and await instructions",
        85 => "instruction: clearance granted, proceed to berth",
        88 => "information: pilot boarding position",
        89 => "information: icebreaker waiting area",
        90 => "information: places of refuge",
        91 => "information: position of icebreakers",
        92 => "information: location of response units",
        93 => "active target of the traffic centre",
        94 => "rogue or suspicious vessel",
        95 => "vessel requesting non-distress assistance",
        96 => "chart feature: sunken vessel",
        97 => "chart feature: submerged object",
        98 => "chart feature: semi-submerged object",
        99 => "chart feature: shoal area",
        100 => "chart feature: shoal area due north",
        101 => "chart feature: shoal area due east",
        102 => "chart feature: shoal area due south",
        103 => "chart feature: shoal area due west",
        104 => "chart feature: channel obstruction",
        105 => "chart feature: reduced vertical clearance",
        106 => "chart feature: bridge closed",
        107 => "chart feature: bridge partially open",
        108 => "chart feature: bridge fully open",
        112 => "report from ship: icing",
        114 => "report from ship: see the text",
        120 => "route: recommended",
        121 => "route: alternative",
        122 => "route: recommended through ice",
        125 => "other: see the text",
        126 => "cancellation",
        _ => return None,
    })
}

/// A route.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// The number that links a text, or a cancellation, to the route of the same sender.
    pub linkage: u16,
    /// Who sends it, a code: 0 a ship, 1 an authority.
    pub sender: u8,
    /// Kind of route, a code: 1 mandatory, 2 recommended, 3 alternative, 4 recommended through ice, 5
    /// the plan of a ship, 31 cancels.
    pub kind: Option<u8>,
    /// When it starts, in UTC.
    pub start: Moment,
    /// How long it is good for, or that the route is cancelled.
    pub lasting: Lasting,
    /// Its points in order. A cancellation may have none.
    pub points: Vec<Option<Position>>,
}

/// The kind of route that cancels another.
const CANCELS_ROUTE: u8 = 31;

/// A route, 1/27 and 1/28.
pub(super) fn route(c: &mut Cursor<'_>) -> Option<Application> {
    let linkage = c.word(10)?;
    let sender = c.byte(3)?;
    let kind = c.code(5, 0)?;
    let start = c.month_day_time()?;
    let lasting = cancelled_if(kind == Some(CANCELS_ROUTE), c.lasting(18)?);
    // How many points the sender says there are, which real senders get wrong.
    c.byte(5)?;
    let points = c.parts(55, 16).and_then(|count| {
        (0..count)
            .map(|_| c.fine_position())
            .collect::<Option<Vec<_>>>()
    });
    let points = unless_cancelled(points, lasting)?;
    Some(Application::Route(Route {
        linkage,
        sender,
        kind,
        start,
        lasting,
        points,
    }))
}

/// A text that belongs to another message of the same sender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedText {
    /// The number that both messages have.
    pub linkage: u16,
    /// The text; empty when there is none.
    pub text: String,
}

/// A text for another message, 1/29 and 1/30.
pub(super) fn linked_text(c: &mut Cursor<'_>) -> Option<Application> {
    Some(Application::LinkedText(LinkedText {
        linkage: c.word(10)?,
        text: c.last_text()?,
    }))
}

/// A text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// Whether the sender asks for a receipt; `None` in types 25 and 26, which cannot ask.
    pub receipt_asked: Option<bool>,
    /// The number of this piece of a longer text, 1 to 2047.
    pub sequence: Option<u16>,
    /// The text; empty when there is none.
    pub text: String,
}

/// A text, 1/0 (ITU-R M.1371-6, Annex 4).
pub(super) fn text(c: &mut Cursor<'_>, slot: bool) -> Option<Application> {
    let receipt_asked = if slot { None } else { Some(c.flag()?) };
    let sequence = c.word(11)?;
    Some(Application::Text(Text {
        receipt_asked,
        sequence: (sequence != 0).then_some(sequence),
        text: c.last_text()?,
    }))
}

/// A fairway is closed.
#[derive(Debug, Clone, PartialEq)]
pub struct FairwayClosed {
    /// Why.
    pub reason: Option<String>,
    /// From which place.
    pub from: Option<String>,
    /// To which place.
    pub to: Option<String>,
    /// How far around it, in metres.
    pub radius: Option<f64>,
    /// From when, in UTC.
    pub start: Moment,
    /// Until when, in UTC.
    pub end: Moment,
}

/// A fairway is closed, 1/13.
pub(super) fn fairway_closed(c: &mut Cursor<'_>) -> Option<Application> {
    let reason = c.text(20)?;
    let from = c.text(20)?;
    let to = c.text(20)?;
    let radius = c.value(Scale::new(10, 0, 1000))?;
    // Metres, kilometres, nautical miles and cables.
    let unit = [1.0, 1000.0, 1852.0, 185.2]
        .get(usize::from(c.byte(2)?))
        .copied()?;
    let start = day_first(c)?;
    let end = day_first(c)?;
    c.end(4)?;
    Some(Application::FairwayClosed(Box::new(FairwayClosed {
        reason,
        from,
        to,
        radius: radius.map(|radius| radius * unit),
        start,
        end,
    })))
}

/// A time whose day comes before its month.
fn day_first(c: &mut Cursor<'_>) -> Option<Moment> {
    let day = c.day()?;
    let month = c.month()?;
    let time = c.time()?;
    Some(Moment { month, day, ..time })
}

/// The signal for the traffic of a harbour or a channel.
#[derive(Debug, Clone, PartialEq)]
pub struct TrafficSignal {
    /// The number that links a text to this message.
    pub linkage: u16,
    /// The name of the station.
    pub station: Option<String>,
    /// Where it is.
    pub position: Option<Position>,
    /// Whether it works, a code: 1 as usual, 2 not as usual.
    pub state: Option<u8>,
    /// The signal now, a code; see [`signal_name`].
    pub signal: Option<u8>,
    /// Hour and minute of the next signal, in UTC.
    pub next_time: Moment,
    /// The signal expected next.
    pub next_signal: Option<u8>,
}

/// The signal for the traffic, 1/19.
pub(super) fn traffic_signal(c: &mut Cursor<'_>) -> Option<Application> {
    let signal = TrafficSignal {
        linkage: c.word(10)?,
        station: c.text(20)?,
        position: c.position()?,
        state: c.code(2, 0)?,
        signal: c.code(5, 0)?,
        next_time: c.time()?,
        next_signal: c.code(5, 0)?,
    };
    c.end(102)?;
    Some(Application::TrafficSignal(Box::new(signal)))
}

const SIGNALS: [&str; 13] = [
    "IALA 1: serious emergency, all vessels stop or divert as instructed",
    "IALA 2: vessels shall not proceed",
    "IALA 3: vessels may proceed, one way traffic",
    "IALA 4: vessels may proceed, two way traffic",
    "IALA 5: a vessel may proceed only with specific orders",
    "IALA 2a: vessels shall not proceed, except outside the main channel",
    "IALA 5a: a vessel may proceed only with specific orders, except outside the main channel",
    "Japan I: inbound only",
    "Japan O: outbound only",
    "Japan F: inbound and outbound",
    "Japan XI: will change to inbound only",
    "Japan XO: will change to outbound only",
    "Japan X: vessels shall not proceed, except with a direction from the authority",
];

/// What a signal for the traffic means; `None` for a reserved number.
pub fn signal_name(signal: u8) -> Option<&'static str> {
    SIGNALS.get(usize::from(signal.checked_sub(1)?)).copied()
}

#[cfg(test)]
pub(super) mod tests;
