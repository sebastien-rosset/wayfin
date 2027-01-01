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
