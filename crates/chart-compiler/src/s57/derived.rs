//! The depths around a hazard, which S-101 portrayal reads and S-57 does not hold (SPEC-0202):
//! `surroundingDepth` and `defaultClearanceDepth`, from the S-101 Data Classification and Encoding
//! Guide 2.0.0, clauses 30.1 and 30.4.

#[cfg(test)]
mod tests;

use chart::model::{Attribute, Cell, Class, Code, EdgeUse, Feature, Geometry, Value};
use chart::pieces::{Bounds, Point, Shape, covers, pieces};

const CATOBS: u16 = 42;
const CATWRK: u16 = 71;
const EXPSOU: u16 = 93;
const HEIGHT: u16 = 95;
const VALSOU: u16 = 179;
const WATLEV: u16 = 187;

/// The most comparisons of positions and boxes for one cell. The NOAA cells ask for far less.
const WORK: u64 = 500_000_000;
/// The most positions of depth areas, and places in their strips, that are held at once: features
/// may share edges, so the areas of a small file can be far larger than it. The NOAA cells hold far
/// fewer.
const HELD: u64 = 8_000_000;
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
    /// `None` when its strips would hold more than `most` places.
    fn new(bounds: Bounds, rings: &[Vec<Point>], depth: Depth, mut most: u64) -> Option<Self> {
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
                most = most.checked_sub(1)?;
                over.strips[strip].push(index);
            }
        }
        Some(over)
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
        // Always dry, or nearly: the guide gives none where the depths around are charted.
        Hazard::Obstruction if matches!(said.water_level, Some(1 | 2 | 7)) && least.is_some() => {
            None
        }
        Hazard::Obstruction | Hazard::Rock => {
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
            (None, Some(1)) if matches!(said.water_level, None | Some(3)) => 20.1,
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
        // A category that is there and cannot be read is not the same as none.
        category: match hazard {
            Hazard::Obstruction => Some(CATOBS),
            Hazard::Wreck => Some(CATWRK),
            Hazard::Rock => None,
        }
        .and_then(|n| feature.written.iter().find(|a| a.code == Code::Number(n)))
        .map(|a| a.text.trim().parse().unwrap_or(0)),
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

/// The positions of the geometry, counted without gathering them.
fn length(cell: &Cell, geometry: &Geometry) -> u64 {
    let run = |run: &Vec<EdgeUse>| -> u64 {
        run.iter()
            .filter_map(|used| cell.edges().get(used.edge))
            .map(|edge| edge.between.len() as u64 + 2)
            .sum()
    };
    match geometry {
        Geometry::None | Geometry::Soundings(_) | Geometry::Point(_) => 1,
        Geometry::Lines(lines) => lines.iter().map(run).sum(),
        Geometry::Area { outer, holes } => run(outer) + holes.iter().map(run).sum::<u64>(),
    }
}

/// The areas that say how deep the water is; `None` when they are more than may be held, as a part
/// of them could miss the shoalest.
fn areas(cell: &Cell, mut held: u64) -> Option<Vec<Over>> {
    let mut found = Vec::new();
    for feature in cell.features() {
        let depth = match (feature.class, &feature.values.depth_from) {
            (Class::UnsurveyedArea, _) => Depth::Unsurveyed,
            (Class::DepthArea | Class::DredgedArea, &Value::Given(from)) => Depth::From(from),
            (Class::DepthArea | Class::DredgedArea, _) => Depth::Unknown,
            _ => continue,
        };
        held = held.checked_sub(length(cell, &feature.geometry))?;
        for rings in parts(cell, feature) {
            let Some(bounds) = bounds(&rings) else {
                continue;
            };
            let over = Over::new(bounds, &rings, depth, held)?;
            held -= over
                .strips
                .iter()
                .map(|strip| strip.len() as u64)
                .sum::<u64>();
            found.push(over);
        }
    }
    Some(found)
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

/// Whether two segments meet: they cross, touch or run along each other.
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
    // Whether a place in line with the segment is on it.
    let within = |from: Point, to: Point, at: Point| {
        (from.longitude.min(to.longitude)..=from.longitude.max(to.longitude))
            .contains(&at.longitude)
            && (from.latitude.min(to.latitude)..=from.latitude.max(to.latitude))
                .contains(&at.latitude)
    };
    let (first, second) = (side(a, b, c), side(a, b, d));
    let (third, fourth) = (side(c, d, a), side(c, d, b));
    (first * second < 0 && third * fourth < 0)
        || (first == 0 && within(a, b, c))
        || (second == 0 && within(a, b, d))
        || (third == 0 && within(c, d, a))
        || (fourth == 0 && within(c, d, b))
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

/// Takes the cost from the work that is left, and says whether there was enough.
fn spend(work: &mut u64, cost: u64) -> bool {
    let enough = *work >= cost;
    *work = work.saturating_sub(cost);
    enough
}

/// Whether the area meets the part; `None` when the work ran out.
fn meets(area: &Over, shape: &Shape, work: &mut u64) -> Option<bool> {
    let (runs, closed) = runs(shape);
    for &at in runs.iter().flat_map(|run| run.iter()) {
        let (met, cost) = area.covers(at);
        if !spend(work, cost) {
            return None;
        }
        if met {
            return Some(true);
        }
    }
    for run in &runs {
        let last = if closed {
            run.len()
        } else {
            run.len().saturating_sub(1)
        };
        for i in 0..last {
            let (met, cost) = area.crossed(run[i], run[(i + 1) % run.len()]);
            if !spend(work, cost) {
                return None;
            }
            if met {
                return Some(true);
            }
        }
    }
    // An area of the hazard may hold the whole of a small depth area.
    let (Shape::Area(rings), Some(own)) = (shape, shape.bounds()) else {
        return Some(false);
    };
    let positions: u64 = runs.iter().map(|run| run.len() as u64).sum();
    for &[at, _] in &area.edges {
        let inside = !apart(own, point(at));
        if !spend(work, if inside { positions + 1 } else { 1 }) {
            return None;
        }
        if inside && covers(rings, at) {
            return Some(true);
        }
    }
    Some(false)
}

/// The attributes to add to each hazard of the cell, by its index, and how many hazards the work
/// ran out before.
pub(super) fn depths(cell: &Cell) -> (Vec<(usize, Vec<Attribute>)>, usize) {
    depths_within(cell, WORK, HELD)
}

/// What the areas of the cell say about the hazard; `None` when the work ran out.
fn around(cell: &Cell, feature: &Feature, areas: &[Over], work: &mut u64) -> Option<Around> {
    // Before its positions are gathered.
    if !spend(work, length(cell, &feature.geometry)) {
        return None;
    }
    let mut around = Around::default();
    for part in pieces(cell, feature) {
        let Some(bounds) = part.shape.bounds() else {
            continue;
        };
        if !spend(work, areas.len() as u64) {
            return None;
        }
        for area in areas.iter().filter(|a| !apart(a.bounds, bounds)) {
            if meets(area, &part.shape, work)? {
                around.add(area.depth);
            }
        }
    }
    Some(around)
}

fn depths_within(cell: &Cell, mut work: u64, held: u64) -> (Vec<(usize, Vec<Attribute>)>, usize) {
    let hazards: Vec<(usize, &Feature, Said)> = cell
        .features()
        .iter()
        .enumerate()
        .filter_map(|(index, feature)| Some((index, feature, said(feature)?)))
        .collect();
    if hazards.is_empty() {
        return (Vec::new(), 0);
    }
    let Some(areas) = areas(cell, held) else {
        return (Vec::new(), hazards.len());
    };
    let mut added = Vec::new();
    let mut left = 0;
    for (index, feature, said) in hazards {
        let Some(around) = around(cell, feature, &areas, &mut work) else {
            left += 1;
            continue;
        };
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
