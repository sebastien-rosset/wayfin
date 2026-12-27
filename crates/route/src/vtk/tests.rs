use geodesy::Position;

use super::*;

/// The fields of a protobuf message, as (number, value or bytes).
fn fields(mut bytes: &[u8]) -> Vec<(u64, Result<u64, Vec<u8>>)> {
    fn varint(bytes: &mut &[u8]) -> u64 {
        let mut value = 0;
        for shift in (0..).step_by(7) {
            let (&byte, rest) = bytes.split_first().expect("a byte");
            *bytes = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                break;
            }
        }
        value
    }
    let mut found = Vec::new();
    while !bytes.is_empty() {
        let key = varint(&mut bytes);
        let value = match key & 7 {
            0 => Ok(varint(&mut bytes)),
            2 => {
                let length = usize::try_from(varint(&mut bytes)).expect("length");
                let (inside, rest) = bytes.split_at(length);
                bytes = rest;
                Err(inside.to_vec())
            }
            other => panic!("wire type {other}"),
        };
        found.push((key >> 3, value));
    }
    found
}

/// The trackpoint of one record, with its sint32 fields undone.
fn trackpoint(record: &[u8]) -> Vec<(u64, i64)> {
    let length = usize::from(u16::from_le_bytes([record[0], record[1]]));
    assert_eq!(length, record.len() - 2);
    let outer = fields(&record[2..]);
    let [(1, Err(inside))] = outer.as_slice() else {
        panic!("not a trackpoint: {outer:?}");
    };
    fields(inside)
        .into_iter()
        .map(|(number, value)| {
            let value = value.expect("a number");
            let signed = matches!(number, 3 | 4 | 7..=10);
            let value = if signed {
                (value >> 1) as i64 ^ -((value & 1) as i64)
            } else {
                value as i64
            };
            (number, value)
        })
        .collect()
}

fn point(attitude: Option<Attitude>) -> Trackpoint {
    Trackpoint {
        millis: 1_700_000_000_250,
        position: Position::from_degrees(-33.5, 151.25).expect("a position"),
        speed: 1852.0 * 6.5 / 3600.0,
        course: 90.4_f64.to_radians(),
        attitude,
    }
}

#[test]
fn a_record_is_a_length_and_a_trackpoint() {
    let mut out = Vec::new();
    write(&point(None), &mut out);
    assert_eq!(
        trackpoint(&out),
        [
            (1, 1_700_000_000),
            (2, 25),
            (3, -335_000_000),
            (4, 1_512_500_000),
            (5, 65),
            (6, 90),
        ]
    );
}

/// As `vtktool.py` of velocitek/vtk_protocol turns a quaternion back: heading, heel, pitch.
fn angles(q: [f64; 4]) -> [f64; 3] {
    let [w, x, y, z] = q;
    let norm = (w * w + x * x + y * y + z * z).sqrt();
    let [w, x, y, z] = [w / norm, x / norm, y / norm, z / norm];
    let roll = (2.0 * (w * x + y * z)).atan2(1.0 - 2.0 * (x * x + y * y));
    let about_y = (2.0 * (w * y - z * x)).clamp(-1.0, 1.0).asin();
    let yaw = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z));
    [
        (-yaw.to_degrees()).rem_euclid(360.0),
        roll.to_degrees(),
        -about_y.to_degrees(),
    ]
}

#[test]
fn heading_heel_and_pitch_read_back() {
    for (heading, heel, pitch) in [
        (0.0, 0.0, 0.0),
        (135.0, 20.0, -3.0),
        (300.0, -35.0, 8.0),
        (45.0, 50.0, 40.0),
    ] {
        let mut out = Vec::new();
        let attitude = Attitude {
            heading: f64::to_radians(heading),
            roll: f64::to_radians(heel),
            pitch: f64::to_radians(pitch),
        };
        write(&point(Some(attitude)), &mut out);
        let found = trackpoint(&out);
        let q = [7, 8, 9, 10].map(|number| {
            found
                .iter()
                .find(|f| f.0 == number)
                .map_or(0.0, |f| f.1 as f64 / 1000.0)
        });
        let read = angles(q);
        for (read, written) in read.iter().zip([heading, heel, pitch]) {
            let off = (read - written + 180.0).rem_euclid(360.0) - 180.0;
            assert!(off.abs() < 0.3, "{read} for {written}");
        }
    }
}

#[test]
fn a_varint_is_seven_bits_a_byte_low_bits_first() {
    for (value, bytes) in [
        (0, &[0x00][..]),
        (127, &[0x7f]),
        (128, &[0x80, 0x01]),
        (300, &[0xac, 0x02]),
    ] {
        let mut out = Vec::new();
        super::varint(value, &mut out);
        assert_eq!(out, bytes, "{value}");
    }
}
