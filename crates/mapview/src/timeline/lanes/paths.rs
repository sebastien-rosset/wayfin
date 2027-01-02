//! SVG path commands for the symbols of the lanes.

use std::fmt::Write as _;

/// The middle of a symbol from the lane's top; the number lies under it.
const MIDDLE: f64 = 16.0;

/// A path being written.
#[derive(Default)]
pub(super) struct Pen(String);

impl Pen {
    pub(super) fn into_commands(self) -> String {
        self.0
    }

    // Writing to a string does not fail.
    pub(super) fn move_to(&mut self, (x, y): (f64, f64)) {
        let _ = write!(self.0, "M{x:.1} {y:.1} ");
    }

    pub(super) fn line_to(&mut self, (x, y): (f64, f64)) {
        let _ = write!(self.0, "L{x:.1} {y:.1} ");
    }

    pub(super) fn close(&mut self) {
        self.0.push_str("Z ");
    }

    /// An arc of a circle to `end`, the long way round if `large`, clockwise if `sweep`.
    fn arc(&mut self, radius: f64, large: bool, sweep: bool, (x, y): (f64, f64)) {
        let (large, sweep) = (u8::from(large), u8::from(sweep));
        let _ = write!(
            self.0,
            "A{radius:.2} {radius:.2} 0 {large} {sweep} {x:.1} {y:.1} "
        );
    }

    fn line(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.move_to(from);
        self.line_to(to);
    }

    fn circle(&mut self, (x, y): (f64, f64), radius: f64) {
        let (left, right) = (x - radius, x + radius);
        let _ = write!(
            self.0,
            "M{left:.1} {y:.1} A{radius} {radius} 0 1 0 {right:.1} {y:.1} \
             A{radius} {radius} 0 1 0 {left:.1} {y:.1} "
        );
    }
}

/// The point `along` a bearing and `aside` to its right from `from`, north being up.
fn off((x, y): (f64, f64), bearing: f64, along: f64, aside: f64) -> (f64, f64) {
    let (east, north) = (bearing.sin(), bearing.cos());
    (
        x + east * along + north * aside,
        y - north * along + east * aside,
    )
}

/// A wind barb at `x`: the shaft points to where the wind comes from, and the feathers are on its
/// right, or `south` of the equator on its left.
pub(super) fn barb(lines: &mut Pen, fills: &mut Pen, x: f64, from: f64, knots: f64, south: bool) {
    if knots < 2.5 {
        lines.circle((x, MIDDLE), 4.0);
        return;
    }
    let station = off((x, MIDDLE), from, -10.0, 0.0);
    let side = if south { -1.0 } else { 1.0 };
    let at = |along: f64, aside: f64| off(station, from, along, side * aside);
    lines.move_to(station);
    lines.line_to(at(20.0, 0.0));
    // In fives of knots; no barb is drawn for more than a hurricane has.
    // The cast holds: from 1 to 60.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let fives = (knots / 5.0).round().clamp(1.0, 60.0) as u32;
    let mut along = 20.0;
    for _ in 0..fives / 10 {
        fills.move_to(at(along, 0.0));
        fills.line_to(at(along, 8.0));
        fills.line_to(at(along - 4.0, 0.0));
        fills.close();
        along -= 5.0;
    }
    for _ in 0..(fives % 10) / 2 {
        lines.move_to(at(along, 0.0));
        lines.line_to(at(along + 2.0, 8.0));
        along -= 4.0;
    }
    if fives % 2 == 1 {
        // A short tick alone is set in from the end, so that it is not taken for a long one.
        if fives == 1 {
            along -= 4.0;
        }
        lines.move_to(at(along, 0.0));
        lines.line_to(at(along + 1.0, 4.0));
    }
}

/// An arrow at `x` that points to `towards`.
pub(super) fn arrow(lines: &mut Pen, x: f64, towards: f64) {
    let at = |along: f64, aside: f64| off((x, MIDDLE), towards, along, aside);
    lines.move_to(at(-9.0, 0.0));
    lines.line_to(at(9.0, 0.0));
    lines.move_to(at(3.0, -5.0));
    lines.line_to(at(9.0, 0.0));
    lines.line_to(at(3.0, 5.0));
}

/// Slack water at `x`.
pub(super) fn diamond(lines: &mut Pen, x: f64) {
    lines.move_to((x - 4.0, MIDDLE));
    lines.line_to((x, MIDDLE - 4.0));
    lines.line_to((x + 4.0, MIDDLE));
    lines.line_to((x, MIDDLE + 4.0));
    lines.close();
}

/// What the sky is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sky {
    Freezing,
    Snow,
    Pellets,
    Mixed,
    Heavy,
    Rain,
    Fog,
    Veiled,
    Cloud,
    Part,
    Clear,
}

/// The middle of a sky icon from the lane's top, higher than another symbol: rain hangs from it.
const SKY_MIDDLE: f64 = 13.0;
/// The size of a sky icon against its drawing.
const SKY_SCALE: f64 = 0.85;

/// The icon of a sky at `x`, as the design draws it: cloud and fog in `ink`, the sun, or by
/// `night` the moon, in `sun`, and what falls in `wet`.
pub(super) fn sky(ink: &mut Pen, sun: &mut Pen, wet: &mut Pen, x: f64, sky: Sky, night: bool) {
    let at = |dx: f64, dy: f64| (x + dx * SKY_SCALE, SKY_MIDDLE + dy * SKY_SCALE);
    let size = |length: f64| length * SKY_SCALE;
    let cloud = |pen: &mut Pen, dx: f64, dy: f64| {
        pen.move_to(at(dx - 9.0, dy + 6.0));
        pen.line_to(at(dx + 7.0, dy + 6.0));
        pen.arc(size(5.0), false, false, at(dx + 7.0, dy - 4.0));
        pen.arc(size(7.0), false, false, at(dx - 6.0, dy - 5.0));
        pen.arc(size(5.5), false, false, at(dx - 9.0, dy + 6.0));
        pen.close();
    };
    // The sun with its rays, or the crescent of the moon.
    let orb = |pen: &mut Pen, dx: f64, dy: f64, radius: f64| {
        if night {
            pen.move_to(at(dx + 2.0, dy - 8.0));
            pen.arc(size(8.0), true, false, at(dx + 8.0, dy + 4.0));
            pen.arc(size(7.0), false, true, at(dx + 2.0, dy - 8.0));
            pen.close();
            return;
        }
        pen.circle(at(dx, dy), size(radius));
        for eighth in 0..8 {
            let bearing = f64::from(eighth) * std::f64::consts::FRAC_PI_4;
            let centre = at(dx, dy);
            pen.line(
                off(centre, bearing, size(radius + 2.0), 0.0),
                off(centre, bearing, size(radius + 5.0), 0.0),
            );
        }
    };
    let drop = |pen: &mut Pen, dx: f64, dy: f64| pen.line(at(dx, dy), at(dx - 2.0, dy + 5.0));
    let flake = |pen: &mut Pen, dx: f64, dy: f64| {
        pen.line(at(dx - 3.0, dy), at(dx + 3.0, dy));
        pen.line(at(dx - 1.5, dy - 2.6), at(dx + 1.5, dy + 2.6));
        pen.line(at(dx + 1.5, dy - 2.6), at(dx - 1.5, dy + 2.6));
    };
    match sky {
        Sky::Clear => orb(sun, 0.0, 0.0, 5.0),
        Sky::Veiled => {
            orb(sun, 0.0, -1.0, 5.0);
            ink.line(at(-11.0, 3.0), at(9.0, 3.0));
            ink.line(at(-7.0, 8.0), at(12.0, 8.0));
        }
        Sky::Part => {
            let lower = if night { -3.0 } else { -4.0 };
            orb(sun, -5.0, lower, 4.0);
            cloud(ink, 2.0, 1.0);
        }
        Sky::Fog => {
            for (row, shift) in [(-7.0, 0.0), (-2.0, 3.0), (3.0, 0.0), (8.0, 3.0)] {
                ink.line(at(-10.0 + shift, row), at(7.0 + shift, row));
            }
        }
        Sky::Cloud => cloud(ink, 0.0, 0.0),
        Sky::Rain => {
            cloud(ink, 0.0, -2.0);
            drop(wet, -4.0, 8.0);
            drop(wet, 4.0, 8.0);
        }
        Sky::Heavy => {
            cloud(ink, 0.0, -2.0);
            for dx in [-7.5, -2.5, 2.5, 7.5] {
                wet.line(at(dx + 1.0, 7.0), at(dx - 3.0, 15.0));
            }
        }
        Sky::Snow => {
            cloud(ink, 0.0, -2.0);
            flake(wet, -5.0, 11.0);
            flake(wet, 5.0, 11.0);
        }
        Sky::Mixed => {
            cloud(ink, 0.0, -2.0);
            drop(wet, -5.0, 8.0);
            flake(wet, 4.0, 11.0);
        }
        Sky::Pellets => {
            cloud(ink, 0.0, -2.0);
            wet.circle(at(-4.0, 11.0), size(2.0));
            wet.circle(at(4.0, 11.0), size(2.0));
        }
        Sky::Freezing => {
            cloud(ink, 0.0, -2.0);
            drop(wet, -3.0, 7.0);
            drop(wet, 5.0, 7.0);
            wet.line(at(-9.0, 15.0), at(9.0, 15.0));
        }
    }
}
