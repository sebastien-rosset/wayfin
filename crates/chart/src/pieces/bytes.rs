//! A shape as bytes: a kind, then for each run its length and the difference of each position
//! from the one before, as variable-length integers.

use super::{HALF_TURN, Point, QUARTER_TURN, Shape};

const POINT: u8 = 0;
const SOUNDINGS: u8 = 1;
const LINE: u8 = 2;
const AREA: u8 = 3;

pub(crate) struct Writer {
    pub(crate) bytes: Vec<u8>,
    last: Point,
}

impl Writer {
    pub(crate) fn new() -> Self {
        Self {
            bytes: Vec::new(),
            last: Point {
                longitude: 0,
                latitude: 0,
            },
        }
    }

    pub(crate) fn number(&mut self, n: u32) {
        // Counted before it is written: a loop that waits for the number to run out could, if
        // wrong, write without end.
        let bytes = (u32::BITS - n.leading_zeros()).div_ceil(7).max(1);
        self.bytes.extend((0..bytes).map(|i| {
            let more = if i + 1 < bytes { 0x80 } else { 0 };
            (n >> (7 * i)) as u8 & 0x7f | more
        }));
    }

    fn position(&mut self, at: Point) {
        for (now, before) in [
            (at.longitude, self.last.longitude),
            (at.latitude, self.last.latitude),
        ] {
            let step = now.wrapping_sub(before);
            // Small either way round zero is small.
            self.number(((step << 1) ^ (step >> 31)) as u32);
        }
        self.last = at;
    }

    pub(crate) fn length(&mut self, n: usize) {
        self.number(u32::try_from(n).unwrap_or(u32::MAX));
    }

    fn run(&mut self, run: &[Point]) {
        self.length(run.len());
        for &at in run {
            self.position(at);
        }
    }
}

/// The shape as bytes.
#[must_use]
pub fn encode(shape: &Shape) -> Vec<u8> {
    let mut to = Writer::new();
    match shape {
        Shape::Point(at) => {
            to.bytes.push(POINT);
            to.position(*at);
        }
        Shape::Soundings(soundings) => {
            to.bytes.push(SOUNDINGS);
            to.length(soundings.len());
            for &(at, depth) in soundings {
                to.position(at);
                to.bytes.extend_from_slice(&depth.to_le_bytes());
            }
        }
        Shape::Line(run) => {
            to.bytes.push(LINE);
            to.run(run);
        }
        Shape::Area(rings) => {
            to.bytes.push(AREA);
            to.length(rings.len());
            for ring in rings {
                to.run(ring);
            }
        }
    }
    to.bytes
}

pub(crate) struct Reader<'a> {
    pub(crate) rest: &'a [u8],
    last: Point,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(rest: &'a [u8]) -> Self {
        Self {
            rest,
            last: Point {
                longitude: 0,
                latitude: 0,
            },
        }
    }

    pub(crate) fn byte(&mut self) -> Option<u8> {
        let (&first, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(first)
    }

    pub(crate) fn number(&mut self) -> Option<u32> {
        let mut n = 0_u64;
        for shift in (0..35).step_by(7) {
            let byte = self.byte()?;
            n |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return u32::try_from(n).ok();
            }
        }
        None
    }

    fn position(&mut self) -> Option<Point> {
        let mut step = || {
            let n = self.number()?;
            Some((n >> 1) as i32 ^ -((n & 1) as i32))
        };
        let (east, north) = (step()?, step()?);
        let at = Point {
            longitude: self.last.longitude.wrapping_add(east),
            latitude: self.last.latitude.wrapping_add(north),
        };
        self.last = at;
        ((-HALF_TURN..=HALF_TURN).contains(&at.longitude)
            && (-QUARTER_TURN..=QUARTER_TURN).contains(&at.latitude))
        .then_some(at)
    }

    /// A count of things of at least `each` bytes, which the rest can hold.
    pub(crate) fn length(&mut self, each: usize) -> Option<usize> {
        let n = usize::try_from(self.number()?).ok()?;
        (n <= self.rest.len() / each).then_some(n)
    }

    fn run(&mut self) -> Option<Vec<Point>> {
        let n = self.length(2)?;
        (0..n).map(|_| self.position()).collect()
    }
}

/// The shape of the bytes, if they are one.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<Shape> {
    let mut from = Reader::new(bytes);
    let shape = match from.byte()? {
        POINT => Shape::Point(from.position()?),
        SOUNDINGS => {
            let n = from.length(10)?;
            let one = |_| {
                let at = from.position()?;
                let (depth, rest) = from.rest.split_first_chunk::<8>()?;
                from.rest = rest;
                let depth = f64::from_le_bytes(*depth);
                depth.is_finite().then_some((at, depth))
            };
            Shape::Soundings((0..n).map(one).collect::<Option<_>>()?)
        }
        LINE => Shape::Line(from.run()?),
        AREA => {
            let n = from.length(1)?;
            Shape::Area((0..n).map(|_| from.run()).collect::<Option<_>>()?)
        }
        _ => return None,
    };
    from.rest.is_empty().then_some(shape)
}
