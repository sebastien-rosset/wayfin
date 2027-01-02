//! SPEC-0237, criteria 1 to 4.

use super::*;

/// A header of a Mercator chart of `width` by `height` pixels around 48° N, 123° W, with four
/// colours and four reference points. `more` is added to it.
pub(crate) fn header_of(width: u32, height: u32, more: &str) -> String {
    let corners = [
        (0, 0, 48.1, -123.1),
        (width, 0, 48.1, -122.9),
        (width, height, 47.9, -122.9),
        (0, height, 47.9, -123.1),
    ];
    let mut header = format!(
        "!comment\r\nVER/2.0\r\nBSB/NA=Test Sound,NU=1234,RA={width},{height},DU=254\r\n\
         KNP/SC=25000,GD=WGS84,PR=MERCATOR\r\n    PP=48.0,DX=2.5\r\n\
         RGB/1,10,20,30\r\nRGB/2,40,50,60\r\nRGB/3,70,80,90\r\n"
    );
    for (n, (x, y, latitude, longitude)) in corners.iter().enumerate() {
        header += &format!("REF/{},{x},{y},{latitude},{longitude}\r\n", n + 1);
    }
    header + more
}

fn variable(mut value: usize, first_bits: u8, high: u8) -> Vec<u8> {
    let mut groups = Vec::new();
    while value >= 1 << first_bits {
        groups.push((value & 0x7f) as u8);
        value >>= 7;
    }
    let mut bytes = vec![high | value as u8];
    for group in groups.iter().rev() {
        if let Some(last) = bytes.last_mut() {
            *last |= 0x80;
        }
        bytes.push(*group);
    }
    bytes
}

/// The file of the header and the rows, with colour numbers of two bits.
pub(crate) fn file_of(header: &str, rows: &[&[(u8, usize)]]) -> Vec<u8> {
    let mut bytes = header.as_bytes().to_vec();
    bytes.extend([0x1a, 0, 2]);
    for (n, runs) in rows.iter().enumerate() {
        bytes.extend(variable(n + 1, 7, 0));
        for &(colour, length) in *runs {
            bytes.extend(variable(length - 1, 5, colour << 5));
        }
        bytes.push(0);
    }
    bytes
}

#[test]
fn the_header_and_every_pixel_are_read() {
    let header = header_of(1000, 2, "PLY/1,48.1,-123.1\r\nDTM/3.6,-7.2\r\n");
    // Runs of more than 32 and of more than 32 * 128 take two and three bytes.
    let bytes = file_of(&header, &[&[(1, 700), (2, 300)], &[(3, 1), (1, 999)]]);
    let kap = read(&bytes).unwrap();
    assert_eq!(
        (kap.number.as_str(), kap.name.as_str()),
        ("1234", "Test Sound")
    );
    assert_eq!((kap.scale, kap.mercator), (Some(25_000), true));
    assert_eq!((kap.width, kap.height), (1000, 2));
    assert_eq!(kap.palette[2], Some([40, 50, 60]));
    assert_eq!(kap.palette[0], None);
    assert_eq!(kap.references.len(), 4);
    assert_eq!(
        kap.references[2],
        Reference {
            x: 1000.0,
            y: 2.0,
            latitude: 47.9,
            longitude: -122.9
        }
    );
    assert_eq!(kap.outline, [(48.1, -123.1)]);
    assert!((kap.shift.0 - 0.001).abs() < 1e-12 && (kap.shift.1 + 0.002).abs() < 1e-12);
    assert!(kap.pixels[..700].iter().all(|&p| p == 1));
    assert!(kap.pixels[700..1000].iter().all(|&p| p == 2));
    assert_eq!(&kap.pixels[1000..1002], [3, 1]);
    assert_eq!(kap.pixels[1999], 1);
}

#[test]
fn a_run_of_thousands_is_read() {
    let bytes = file_of(&header_of(9000, 1, ""), &[&[(2, 9000)]]);
    assert!(read(&bytes).unwrap().pixels.iter().all(|&p| p == 2));
}

#[test]
fn a_short_row_ends_transparent_and_a_long_run_is_cut() {
    let bytes = file_of(&header_of(4, 2, ""), &[&[(1, 2)], &[(2, 9)]]);
    assert_eq!(read(&bytes).unwrap().pixels, [1, 1, 0, 0, 2, 2, 2, 2]);
}

#[test]
fn a_nos_record_is_read_as_a_bsb_one() {
    let header = header_of(2, 1, "").replace(
        "BSB/NA=Test Sound,NU=1234,RA=2,1,DU=254",
        "NOS/NA=Old,NU=7,RA=9,9,2,1,DU=254",
    );
    let kap = read(&file_of(&header, &[&[(1, 2)]])).unwrap();
    assert_eq!((kap.width, kap.height, kap.number.as_str()), (2, 1, "7"));
}

fn refused(header: &str) -> KapError {
    read(&file_of(header, &[&[(1, 2)]])).unwrap_err()
}

#[test]
fn what_is_not_a_whole_chart_is_refused() {
    assert_eq!(read(b"PK\x03\x04 nothing"), Err(KapError::NotAChart));
    assert_eq!(read(b"BSB/NA=a,NU=1,RA=1,1"), Err(KapError::CutShort));
    assert_eq!(read(b"VER/2.0\x1a\x00\x02"), Err(KapError::NotAChart));
    let whole = file_of(&header_of(4, 2, ""), &[&[(1, 4)], &[(2, 4)]]);
    for cut in (whole.len() - 8)..whole.len() {
        assert_eq!(read(&whole[..cut]), Err(KapError::CutShort), "{cut}");
    }
    let mut bits = file_of(&header_of(2, 1, ""), &[&[(1, 2)]]);
    let at = bits.windows(2).position(|p| p == [0x1a, 0]).unwrap() + 2;
    bits[at] = 8;
    assert_eq!(read(&bits), Err(KapError::CutShort));
}

#[test]
fn a_chart_over_a_limit_is_refused() {
    assert_eq!(refused(&header_of(40_001, 1, "")), KapError::TooLarge);
    assert_eq!(refused(&header_of(1, 40_001, "")), KapError::TooLarge);
    assert_eq!(refused(&header_of(20_001, 20_000, "")), KapError::TooLarge);
    // Within the limits, but the file has no rows for it.
    assert_eq!(refused(&header_of(20_000, 20_000, "")), KapError::CutShort);
}

#[test]
fn a_chart_that_cannot_be_placed_or_drawn_is_refused() {
    let whole = header_of(2, 1, "");
    let without = |tag: &str| {
        let kept: Vec<&str> = whole.lines().filter(|l| !l.starts_with(tag)).collect();
        kept.join("\r\n") + "\r\n"
    };
    assert_eq!(refused(&whole.replace("NU=1234", "NU=")), KapError::NoName);
    assert_eq!(
        refused(&whole.replace("RA=2,1", "RA=0,1")),
        KapError::NoSize
    );
    assert_eq!(
        refused(&whole.replace("RA=2,1", "XX=2,1")),
        KapError::NoSize
    );
    assert_eq!(refused(&without("RGB/")), KapError::NoPalette);
    assert_eq!(
        refused(&without("REF/1").replace("REF/2", "XXX/2")),
        KapError::TooFewReferences
    );
    // A second order fit needs six points.
    let other = whole.replace("PR=MERCATOR", "PR=POLYCONIC");
    assert_eq!(refused(&other), KapError::TooFewReferences);
    assert_eq!(
        refused(&whole.replace("GD=WGS84", "GD=NAD27")),
        KapError::UnknownDatum
    );
    let shifted = whole.replace("GD=WGS84", "GD=NAD27") + "DTM/1,1\r\n";
    assert!(read(&file_of(&shifted, &[&[(1, 2)]])).is_ok());
}

// SPEC-0237, criterion 13: an obfuscated file is the chart with 9 added to every byte.
#[test]
fn an_obfuscated_file_reads_as_the_chart_it_hides() {
    let plain = file_of(&header_of(4, 2, ""), &[&[(1, 4)], &[(2, 4)]]);
    let hidden: Vec<u8> = plain.iter().map(|byte| byte.wrapping_add(9)).collect();
    assert_eq!(read(&hidden), read(&plain));
    assert!(read(&hidden).is_ok());
    for cut in (hidden.len() - 8)..hidden.len() {
        assert_eq!(read(&hidden[..cut]), Err(KapError::CutShort), "{cut}");
    }
}
