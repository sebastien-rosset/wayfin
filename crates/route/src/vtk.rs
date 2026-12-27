//! Velocitek VTK (SPEC-0167), as `velocitek/vtk_protocol` defines it: records of a two-byte
//! little-endian length and a protobuf message. Only trackpoints are written.

use geodesy::Position;

/// Metres per second in a knot.
const KNOT: f64 = 1852.0 / 3600.0;

/// How the boat was turned, in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attitude {
    /// From magnetic north.
    pub heading: f64,
    /// Positive with the starboard side down.
    pub roll: f64,
    /// Positive with the bow up.
    pub pitch: f64,
}

/// One point of a track with what was measured there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trackpoint {
    /// Milliseconds since 1970-01-01 UTC.
    pub millis: i64,
    /// Where.
    pub position: Position,
    /// Speed over ground, in metres per second.
    pub speed: f64,
    /// Course over ground from true north, in radians.
    pub course: f64,
    /// How it was turned; `None` when not all of it was measured.
    pub attitude: Option<Attitude>,
}

fn varint(mut value: u64, out: &mut Vec<u8>) {
    // Seven bits a byte, so ten bytes hold 64 bits. The bound also ends the loop when a mutation
    // run breaks the test below, which would otherwise take all the memory of the machine.
    for _ in 0..9 {
        if value < 0x80 {
            break;
        }
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// A number field; protobuf reads a field that is not there as 0.
fn number(field: u32, value: u64, out: &mut Vec<u8>) {
    if value != 0 {
        varint(u64::from(field) << 3, out);
        varint(value, out);
    }
}

fn signed(field: u32, value: f64, out: &mut Vec<u8>) {
    let value = value.round() as i32;
    number(field, u64::from(((value << 1) ^ (value >> 31)) as u32), out);
}

/// The quaternion of an attitude, as the converter of the format reads it: about the three axes
/// by the roll, then the pitch and the heading, both turned the other way.
fn quaternion(attitude: Attitude) -> [f64; 4] {
    let (sr, cr) = (attitude.roll / 2.0).sin_cos();
    let (sp, cp) = (-attitude.pitch / 2.0).sin_cos();
    let (sy, cy) = (-attitude.heading / 2.0).sin_cos();
    [
        cr * cp * cy + sr * sp * sy,
        sr * cp * cy - cr * sp * sy,
        cr * sp * cy + sr * cp * sy,
        cr * cp * sy - sr * sp * cy,
    ]
}

/// Adds the record of a point. A time before 1970 or past the format's range writes nothing and
/// says so.
pub fn write(point: &Trackpoint, out: &mut Vec<u8>) -> bool {
    let Ok(seconds) = u32::try_from(point.millis.div_euclid(1000)) else {
        return false;
    };
    let mut inside = Vec::new();
    number(1, u64::from(seconds), &mut inside);
    number(
        2,
        point.millis.rem_euclid(1000).unsigned_abs() / 10,
        &mut inside,
    );
    signed(3, point.position.latitude_degrees() * 1e7, &mut inside);
    signed(4, point.position.longitude_degrees() * 1e7, &mut inside);
    let deciknots = (point.speed / KNOT * 10.0).round().max(0.0) as u32;
    number(5, u64::from(deciknots), &mut inside);
    let degrees = point.course.to_degrees().round().rem_euclid(360.0) as u32;
    number(6, u64::from(degrees), &mut inside);
    if let Some(attitude) = point.attitude {
        for (field, part) in (7..).zip(quaternion(attitude)) {
            signed(field, part * 1000.0, &mut inside);
        }
    }
    let mut record = Vec::new();
    // Field 1 of a record, a message.
    varint(1 << 3 | 2, &mut record);
    varint(inside.len() as u64, &mut record);
    record.append(&mut inside);
    let Ok(length) = u16::try_from(record.len()) else {
        return false;
    };
    out.extend_from_slice(&length.to_le_bytes());
    out.append(&mut record);
    true
}

#[cfg(test)]
mod tests;
