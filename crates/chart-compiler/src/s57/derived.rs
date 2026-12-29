//! The depths around a hazard, which S-101 portrayal reads and S-57 does not hold (SPEC-0202):
//! `surroundingDepth` and `defaultClearanceDepth`, from the S-101 Data Classification and Encoding
//! Guide 2.0.0, clauses 30.1 and 30.4.

#[cfg(test)]
mod tests;

use chart::model::{Attribute, Cell, Class, Code, Feature, Geometry, Value};
use chart::pieces::{Bounds, Point, Shape, covers, pieces};

const CATOBS: u16 = 42;
const CATWRK: u16 = 71;
const EXPSOU: u16 = 93;
const HEIGHT: u16 = 95;
const VALSOU: u16 = 179;
const WATLEV: u16 = 187;

/// The most comparisons of positions and boxes for one cell. The NOAA cells ask for far less.
const WORK: u64 = 500_000_000;
/// 180 degrees in the units of a [`Point`].
const HALF_TURN: i64 = 1_800_000_000;

/// The hazards that S-101 gives these attributes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hazard {
    Obstruction,
    Rock,
    Wreck,
}

/// What an S-57 cell wrote about a hazard. A code is `None` where there is none or it is unreadable.
struct Said {
    hazard: Hazard,
    sounded: bool,
    height: bool,
    /// CATOBS of an obstruction, CATWRK of a wreck.
    category: Option<u32>,
    exposition: Option<u32>,
    water_level: Option<u32>,
}

/// What the areas over a hazard say.
#[derive(Default)]
struct Around {
    unsurveyed: bool,
    /// A depth area or dredged area that charts no minimum depth.
    unknown: bool,
    /// The least and the greatest of the charted minimum depths.
    depths: Option<(f64, f64)>,
}

impl Around {
    fn add(&mut self, area: Depth) {
        match area {
            Depth::Unsurveyed => self.unsurveyed = true,
            Depth::Unknown => self.unknown = true,
            Depth::From(depth) => {
                let (least, greatest) = self.depths.unwrap_or((depth, depth));
                self.depths = Some((least.min(depth), greatest.max(depth)));
            }
        }
    }

    fn covered(&self) -> bool {
        self.unsurveyed || self.unknown || self.depths.is_some()
    }

    fn surrounding(&self) -> Option<f64> {
        self.depths
            .map(|depths| depths.1)
            .or_else(|| (self.unsurveyed && !self.unknown).then_some(0.0))
    }

    /// The shoalest depth, where every covering area charts one.
    fn least(&self) -> Option<f64> {
        (!self.unsurveyed && !self.unknown)
            .then_some(self.depths)
            .flatten()
            .map(|depths| depths.0)
    }
}

#[derive(Clone, Copy)]
enum Depth {
    Unsurveyed,
    Unknown,
    From(f64),
}

/// Part of an area that says how deep it is, its edges kept by the latitudes they reach so that a
/// place is compared with few of them.
struct Over {
    bounds: Bounds,
    edges: Vec<[Point; 2]>,
    strips: Vec<Vec<usize>>,
    depth: Depth,
}

/// The most strips of an area: what an edge can add to the memory is bounded by it.
const STRIPS: usize = 64;

impl Over {
    fn new(bounds: Bounds, rings: &[Vec<Point>], depth: Depth) -> Self {
        let edges: Vec<[Point; 2]> = rings
            .iter()
            .flat_map(|ring| (0..ring.len()).map(|i| [ring[i], ring[(i + 1) % ring.len()]]))
            .collect();
        let count = (edges.len() / 8).clamp(1, STRIPS);
        let mut over = Self {
            bounds,
            edges,
            strips: vec![Vec::new(); count],
            depth,
        };
        for index in 0..over.edges.len() {
            let [a, b] = over.edges[index];
            for strip in
                over.strip(a.latitude.min(b.latitude))..=over.strip(a.latitude.max(b.latitude))
            {
                over.strips[strip].push(index);
            }
        }
        over
    }

    /// The strip of a latitude; the first or the last for one outside the area.
    fn strip(&self, latitude: i32) -> usize {
        let height = i64::from(self.bounds.north) - i64::from(self.bounds.south) + 1;
        let up = (i64::from(latitude) - i64::from(self.bounds.south)).clamp(0, height - 1);
        (up * self.strips.len() as i64 / height) as usize
    }

    /// Whether the place is inside an odd number of the rings or on one, and what it cost to say.
    fn covers(&self, at: Point) -> (bool, u64) {
        if at.longitude < self.bounds.west
            || at.longitude > self.bounds.east
            || at.latitude < self.bounds.south
            || at.latitude > self.bounds.north
        {
            return (false, 1);
        }
        let (x, y) = (i128::from(at.longitude), i128::from(at.latitude));
        let near = &self.strips[self.strip(at.latitude)];
        let mut inside = false;
        for &index in near {
            let [a, b] = self.edges[index];
            let (ax, ay) = (i128::from(a.longitude), i128::from(a.latitude));
            let (bx, by) = (i128::from(b.longitude), i128::from(b.latitude));
            let cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
            if cross == 0
                && (ax.min(bx)..=ax.max(bx)).contains(&x)
                && (ay.min(by)..=ay.max(by)).contains(&y)
            {
                return (true, near.len() as u64);
            }
            // A ray to the east crosses the edge.
            if (ay > y) != (by > y) && (cross > 0) == (by > ay) {
                inside = !inside;
            }
        }
        (inside, near.len() as u64)
    }

    /// Whether an edge of the area crosses the segment, and what it cost to say.
    fn crossed(&self, a: Point, b: Point) -> (bool, u64) {
        let mut cost = 1;
        for strip in self.strip(a.latitude.min(b.latitude))..=self.strip(a.latitude.max(b.latitude))
        {
            for &index in &self.strips[strip] {
                cost += 1;
                let [c, d] = self.edges[index];
                // Most edges are wholly to one side.
                if c.longitude.max(d.longitude) >= a.longitude.min(b.longitude)
                    && c.longitude.min(d.longitude) <= a.longitude.max(b.longitude)
                    && cross(a, b, c, d)
                {
                    return (true, cost);
                }
            }
        }
        (false, cost)
    }
}

/// Tables 30.1 to 30.3 of the guide; `None` where no clearance depth is given.
fn clearance(said: &Said, around: &Around) -> Option<f64> {
    if said.sounded || said.height || !around.covered() {
        return None;
    }
    let least = around.least();
    let wet = said.water_level == Some(3);
    // Within the range of the depth area: its least depth, where all are known.
    let within = wet && matches!(said.exposition, Some(1 | 3));
    let by_water_level = match said.water_level {
        Some(3) => 0.1,
        Some(5) => 0.0,
        _ => -15.0,
    };
    match said.hazard {
        Hazard::Obstruction if matches!(said.water_level, Some(1 | 2 | 7)) => None,
        Hazard::Obstruction | Hazard::Rock => {
            if said.hazard == Hazard::Rock && matches!(said.water_level, Some(1 | 2)) {
                return None;
            }
            match least {
                Some(depth) if within => Some(depth),
                // A foul area.
                _ if said.hazard == Hazard::Obstruction && said.category == Some(6) => Some(0.1),
                _ => Some(by_water_level),
            }
        }
        Hazard::Wreck => Some(match (least, said.category) {
            (Some(depth), _) if within => depth,
            // A dangerous wreck is category 2; category 1 is not dangerous to shipping.
            (Some(depth), Some(1)) => (depth - 66.0).max(20.1),
            (None, Some(1)) if !matches!(said.water_level, Some(4 | 5)) => 20.1,
            (_, None) if matches!(said.water_level, Some(3 | 5)) => 0.0,
            _ => -15.0,
        }),
    }
}

/// The text of a depth, to the decimetre.
fn text(depth: f64) -> String {
    ((depth * 10.0).round() / 10.0).to_string()
}

fn code(written: &[Attribute], number: u16) -> Option<&str> {
    written
        .iter()
        .find(|a| a.code == Code::Number(number) && !a.national && !a.text.is_empty())
        .map(|a| a.text.as_str())
}

fn said(feature: &Feature) -> Option<Said> {
    let hazard = match &*feature.name {
        "Obstruction" => Hazard::Obstruction,
        "UnderwaterAwashRock" => Hazard::Rock,
        "Wreck" => Hazard::Wreck,
        _ => return None,
    };
    let number = |n| code(&feature.written, n).and_then(|text| text.trim().parse().ok());
    Some(Said {
        hazard,
        sounded: code(&feature.written, VALSOU).is_some(),
        height: hazard != Hazard::Rock && code(&feature.written, HEIGHT).is_some(),
        category: match hazard {
            Hazard::Obstruction => number(CATOBS),
            Hazard::Wreck => number(CATWRK),
            Hazard::Rock => None,
        },
        exposition: number(EXPSOU),
        water_level: number(WATLEV),
    })
}

/// The rings of an area as the cell holds them, none repeating its first position; or, across the
/// 180° meridian, the parts that the store cuts it into. Cutting every area costs far more than the
/// rest of the reading.
fn parts(cell: &Cell, feature: &Feature) -> Vec<Vec<Vec<Point>>> {
    let Geometry::Area { outer, holes } = &feature.geometry else {
        return Vec::new();
    };
    let rings: Vec<Vec<Point>> = std::iter::once(outer)
        .chain(holes)
        .map(|run| {
            let mut ring: Vec<Point> = cell.positions(run).into_iter().map(Point::new).collect();
            ring.pop();
            ring
        })
        .collect();
    let wraps = bounds(&rings).is_some_and(|b| i64::from(b.east) - i64::from(b.west) > HALF_TURN);
    if !wraps {
        return vec![rings];
    }
    pieces(cell, feature)
        .into_iter()
        .filter_map(|piece| match piece.shape {
            Shape::Area(rings) => Some(rings),
            _ => None,
        })
        .collect()
}

fn bounds(rings: &[Vec<Point>]) -> Option<Bounds> {
    let mut all = rings.iter().flatten();
    let first = all.next()?;
    let start = Bounds {
        west: first.longitude,
        east: first.longitude,
        south: first.latitude,
        north: first.latitude,
    };
    Some(all.fold(start, |b, at| Bounds {
        west: b.west.min(at.longitude),
        east: b.east.max(at.longitude),
        south: b.south.min(at.latitude),
        north: b.north.max(at.latitude),
    }))
}

fn areas(cell: &Cell) -> Vec<Over> {
    let mut found = Vec::new();
    for feature in cell.features() {
        let depth = match (feature.class, &feature.values.depth_from) {
            (Class::UnsurveyedArea, _) => Depth::Unsurveyed,
            (Class::DepthArea | Class::DredgedArea, &Value::Given(from)) => Depth::From(from),
            (Class::DepthArea | Class::DredgedArea, _) => Depth::Unknown,
            _ => continue,
        };
        for rings in parts(cell, feature) {
            let Some(bounds) = bounds(&rings) else {
                continue;
            };
            found.push(Over::new(bounds, &rings, depth));
        }
    }
    found
}

/// The box of one position.
fn point(at: Point) -> Bounds {
    Bounds {
        west: at.longitude,
        east: at.longitude,
        south: at.latitude,
        north: at.latitude,
    }
}

fn apart(a: Bounds, b: Bounds) -> bool {
    a.east < b.west || b.east < a.west || a.north < b.south || b.north < a.south
}

/// Whether two segments cross, each with an end on both sides of the other.
fn cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let side = |from: Point, to: Point, at: Point| {
        let along = (
            i128::from(to.longitude) - i128::from(from.longitude),
            i128::from(to.latitude) - i128::from(from.latitude),
        );
        let off = (
            i128::from(at.longitude) - i128::from(from.longitude),
            i128::from(at.latitude) - i128::from(from.latitude),
        );
        (along.0 * off.1 - along.1 * off.0).signum()
    };
    side(a, b, c) * side(a, b, d) < 0 && side(c, d, a) * side(c, d, b) < 0
}

/// The positions of a part of a hazard, and whether it is an area.
fn runs(shape: &Shape) -> (Vec<&[Point]>, bool) {
    match shape {
        Shape::Point(at) => (vec![std::slice::from_ref(at)], false),
        Shape::Line(run) => (vec![run], false),
        Shape::Area(rings) => (rings.iter().map(Vec::as_slice).collect(), true),
        Shape::Soundings(_) => (Vec::new(), false),
    }
}

/// Whether the area meets the part, and what it cost to say.
fn meets(area: &Over, shape: &Shape) -> (bool, u64) {
    let (runs, closed) = runs(shape);
    let mut cost = 0;
    let mut told = |(met, spent): (bool, u64)| {
        cost += spent;
        met
    };
    let met = runs
        .iter()
        .flat_map(|run| run.iter())
        .any(|&at| told(area.covers(at)))
        || runs.iter().any(|run| {
            let last = if closed {
                run.len()
            } else {
                run.len().saturating_sub(1)
            };
            (0..last).any(|i| told(area.crossed(run[i], run[(i + 1) % run.len()])))
        })
        // An area of the hazard may hold the whole of a small depth area.
        || matches!(shape, Shape::Area(rings)
            if shape.bounds().is_some_and(|own| {
                area.edges
                    .iter()
                    .any(|&[at, _]| !apart(own, point(at)) && covers(rings, at))
            }));
    if closed {
        cost += area.edges.len() as u64 * runs.iter().map(|run| run.len() as u64).sum::<u64>();
    }
    (met, cost)
}

/// The attributes to add to each hazard of the cell, by its index, and how many hazards the work
/// ran out before.
pub(super) fn depths(cell: &Cell) -> (Vec<(usize, Vec<Attribute>)>, usize) {
    depths_within(cell, WORK)
}

fn depths_within(cell: &Cell, mut work: u64) -> (Vec<(usize, Vec<Attribute>)>, usize) {
    if !cell.features().iter().any(|f| said(f).is_some()) {
        return (Vec::new(), 0);
    }
    let areas = areas(cell);
    let mut added = Vec::new();
    let mut left = 0;
    for (index, feature) in cell.features().iter().enumerate() {
        let Some(said) = said(feature) else {
            continue;
        };
        let mut around = Around::default();
        for part in pieces(cell, feature) {
            let Some(bounds) = part.shape.bounds() else {
                continue;
            };
            work = work.saturating_sub(areas.len() as u64);
            for area in areas.iter().filter(|a| !apart(a.bounds, bounds)) {
                if work == 0 {
                    break;
                }
                let (met, cost) = meets(area, &part.shape);
                work = work.saturating_sub(cost);
                if met {
                    around.add(area.depth);
                }
            }
        }
        if work == 0 {
            left += 1;
            continue;
        }
        let attributes: Vec<Attribute> = [
            ("surroundingDepth", around.surrounding()),
            ("defaultClearanceDepth", clearance(&said, &around)),
        ]
        .into_iter()
        .filter_map(|(name, depth)| {
            Some(Attribute {
                code: Code::Name(name.into()),
                text: text(depth?),
                national: false,
            })
        })
        .collect();
        if !attributes.is_empty() {
            added.push((index, attributes));
        }
    }
    (added, left)
}
