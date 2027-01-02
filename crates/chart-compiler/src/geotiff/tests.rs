//! SPEC-0240, criteria 1, 2, 4 and 5.

use tiff::encoder::{Compression, DeflateLevel};
use tiff::encoder::{TiffEncoder, colortype};

use super::*;
use crate::raster::decoded;

/// Keys of a geographic WGS84 file whose positions are of pixel corners.
const GEOGRAPHIC: &[u16] = &[1, 1, 0, 2, 1024, 0, 1, 2, 2048, 0, 1, 4326];

/// What a test's file holds beside its pixels.
struct Tags<'a> {
    keys: &'a [u16],
    /// The position of the north-west corner and the size of a pixel.
    at: Option<((f64, f64), (f64, f64))>,
    no_data: Option<&'a str>,
    map: Option<&'a [u16]>,
    extra: Option<u16>,
    compression: Compression,
}

impl Default for Tags<'_> {
    fn default() -> Self {
        Self {
            keys: GEOGRAPHIC,
            at: Some(((-123.0, 48.0), (0.001, 0.001))),
            no_data: None,
            map: None,
            extra: None,
            compression: Compression::Uncompressed,
        }
    }
}

fn file<C: colortype::ColorType<Inner = u8>>(width: u32, data: &[u8], tags: &Tags<'_>) -> Vec<u8> {
    let height = data.len() as u32 / width / C::BITS_PER_SAMPLE.len() as u32;
    let mut bytes = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut bytes)
        .unwrap()
        .with_compression(tags.compression);
    let mut image = encoder.new_image::<C>(width, height).unwrap();
    let directory = image.encoder();
    directory
        .write_tag(Tag::GeoKeyDirectoryTag, tags.keys)
        .unwrap();
    if let Some(((x, y), (sx, sy))) = tags.at {
        let tie = [0.0, 0.0, 0.0, x, y, 0.0];
        directory
            .write_tag(Tag::ModelTiepointTag, &tie[..])
            .unwrap();
        directory
            .write_tag(Tag::ModelPixelScaleTag, &[sx, sy, 0.0][..])
            .unwrap();
    }
    if let Some(none) = tags.no_data {
        directory.write_tag(Tag::GdalNodata, none).unwrap();
    }
    if let Some(map) = tags.map {
        directory.write_tag(Tag::ColorMap, map).unwrap();
    }
    if let Some(extra) = tags.extra {
        directory
            .write_tag(Tag::ExtraSamples, &[extra][..])
            .unwrap();
    }
    image.write_data(data).unwrap();
    bytes.into_inner()
}

/// The colour of the finest tile at a latitude and longitude.
fn seen(made: &(RasterChart, Tiles), latitude: f64, longitude: f64) -> Option<[u8; 3]> {
    let zoom = made.0.max_zoom;
    let across = 256.0 * f64::from(1_u32 << zoom);
    let (u, v) = world(latitude, longitude);
    let (x, y) = ((u * across) as u32, (v * across) as u32);
    let tile = decoded(made.1.get(&(zoom, x / 256, y / 256))?).unwrap();
    let at = ((y % 256) * 256 + x % 256) as usize * 4;
    (tile[at + 3] > 0).then(|| [tile[at], tile[at + 1], tile[at + 2]])
}

/// Four pixels, west to east, of one row each a colour, repeated down eight rows.
fn four<const N: usize>(pixels: [[u8; N]; 4]) -> Vec<u8> {
    let row: Vec<u8> = pixels.iter().flat_map(|p| p.repeat(8)).collect();
    row.repeat(8)
}

/// The colour in the middle of each of the four runs of a file of `four`.
fn colours(bytes: Vec<u8>) -> [Option<[u8; 3]>; 4] {
    let made = pyramid(bytes, "map").unwrap();
    [4.0, 12.0, 20.0, 28.0].map(|column| seen(&made, 47.996, -123.0 + column * 0.001))
}

#[test]
fn each_kind_of_picture_is_tiled() {
    let tags = Tags::default();
    let rgb = [[10, 20, 30], [40, 50, 60], [70, 80, 90], [1, 2, 3]];
    let expected = rgb.map(Some);
    for compression in [
        Compression::Uncompressed,
        Compression::Lzw,
        Compression::Deflate(DeflateLevel::Fast),
    ] {
        let tags = Tags {
            compression,
            ..Tags::default()
        };
        assert_eq!(
            colours(file::<colortype::RGB8>(32, &four(rgb), &tags)),
            expected
        );
    }
    let grey = four([[9], [99], [199], [255]]);
    assert_eq!(
        colours(file::<colortype::Gray8>(32, &grey, &tags)),
        [9, 99, 199, 255].map(|g| Some([g; 3]))
    );
    let rgba = four([
        [10, 20, 30, 255],
        [40, 50, 60, 0],
        [70, 80, 90, 1],
        [1, 2, 3, 255],
    ]);
    assert_eq!(
        colours(file::<colortype::RGBA8>(32, &rgba, &tags)),
        [
            Some([10, 20, 30]),
            None,
            Some([70, 80, 90]),
            Some([1, 2, 3])
        ]
    );
}

#[test]
fn a_palette_picture_has_its_colours_and_no_data_is_transparent() {
    let mut map = vec![0_u16; 768];
    for (number, colour) in [[10, 20, 30], [40, 50, 60]].iter().enumerate() {
        for (part, &value) in colour.iter().enumerate() {
            map[part * 256 + number] = value << 8;
        }
    }
    let tags = Tags {
        map: Some(&map),
        no_data: Some("7"),
        ..Tags::default()
    };
    let mut bytes = file::<colortype::Gray8>(32, &four([[0], [1], [7], [0]]), &tags);
    // The encoder writes no palette pictures: say it is one.
    let entry = bytes
        .windows(8)
        .position(|w| w == [6, 1, 3, 0, 1, 0, 0, 0])
        .unwrap();
    bytes[entry + 8] = 3;
    let first = Some([10, 20, 30]);
    assert_eq!(colours(bytes), [first, Some([40, 50, 60]), None, first]);
}

#[test]
fn each_system_places_a_position_at_its_pixel() {
    let zone = Zone {
        number: 10,
        south: false,
    };
    let (easting, northing) = zone.forward(48.0, -123.0);
    let across = 2.0 * PI * RADIUS;
    let (u, v) = world(48.0, -123.0);
    let utm: &[u16] = &[1, 1, 0, 2, 1024, 0, 1, 1, 3072, 0, 1, 32610];
    let nad: &[u16] = &[1, 1, 0, 2, 1024, 0, 1, 1, 3072, 0, 1, 26910];
    let mercator: &[u16] = &[1, 1, 0, 2, 1024, 0, 1, 1, 3072, 0, 1, 3857];
    let cases = [
        (GEOGRAPHIC, (-123.0, 48.0), 0.001),
        (utm, (easting, northing), 100.0),
        (nad, (easting, northing), 100.0),
        (mercator, ((u - 0.5) * across, (0.5 - v) * across), 100.0),
    ];
    for (keys, corner, size) in cases {
        let tags = Tags {
            keys,
            at: Some((corner, (size, size))),
            ..Tags::default()
        };
        // The north-west pixel of 8 by 8 is another colour than the rest.
        let mut data = vec![200; 64];
        data[0] = 100;
        let made = pyramid(file::<colortype::Gray8>(8, &data, &tags), "map").unwrap();
        let bounds = made.0.bounds;
        assert!((bounds.north - 48.0).abs() < 0.001, "{bounds:?}");
        assert!((bounds.west + 123.0).abs() < 0.001, "{bounds:?}");
        // Inside the first pixel, a quarter of the way from its corner; then the next one east.
        let part = |of: f64| (bounds.east - bounds.west) / 8.0 * of;
        let south = (bounds.north - bounds.south) / 32.0;
        assert_eq!(
            seen(&made, 48.0 - south, -123.0 + part(0.25)),
            Some([100; 3]),
            "{keys:?}"
        );
        assert_eq!(
            seen(&made, 48.0 - south, -123.0 + part(1.5)),
            Some([200; 3]),
            "{keys:?}"
        );
    }
}

#[test]
fn a_matrix_and_points_place_the_picture() {
    let tie = [1.0, 2.0, 0.0, 10.0, 20.0, 0.0];
    let scale = [2.0, 3.0, 0.0];
    let from_tie = Affine::of(None, Some(&tie), Some(&scale)).unwrap();
    assert_eq!(from_tie.at((1.0, 2.0)), (10.0, 20.0));
    assert_eq!(from_tie.at((2.0, 3.0)), (12.0, 17.0));
    let matrix = [
        2.0, 0.5, 0.0, 8.0, 0.25, -3.0, 0.0, 26.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let from_matrix = Affine::of(Some(&matrix), Some(&tie), Some(&scale)).unwrap();
    assert_eq!(from_matrix, Affine([2.0, 0.5, 8.0, 0.25, -3.0, 26.0]));
    let back = from_matrix
        .inverse()
        .unwrap()
        .at(from_matrix.at((5.0, 7.0)));
    assert!((back.0 - 5.0).abs() < 1e-9 && (back.1 - 7.0).abs() < 1e-9);
    // Positions of pixel middles put the corner half a pixel north-west.
    assert_eq!(from_tie.of_points().at((0.5, 0.5)), from_tie.at((0.0, 0.0)));
    assert!(Affine([1.0, 1.0, 0.0, 1.0, 1.0, 0.0]).inverse().is_none());
    assert!(Affine::of(None, Some(&tie), None).is_none());
}

fn why(bytes: Vec<u8>) -> String {
    match pyramid(bytes, "map") {
        Err(RasterFailure::Refused(why)) => why,
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_cannot_be_read_or_placed_is_refused() {
    let data = vec![1; 64];
    let gray = |tags: &Tags<'_>| file::<colortype::Gray8>(8, &data, tags);
    let other: &[u16] = &[1, 1, 0, 2, 1024, 0, 1, 1, 3072, 0, 1, 27700];
    let tags = Tags {
        keys: other,
        ..Tags::default()
    };
    assert!(why(gray(&tags)).contains("EPSG:27700"));
    let geographic: &[u16] = &[1, 1, 0, 2, 1024, 0, 1, 2, 2048, 0, 1, 4267];
    let tags = Tags {
        keys: geographic,
        ..Tags::default()
    };
    assert!(why(gray(&tags)).contains("EPSG:4267"));
    let tags = Tags {
        at: None,
        ..Tags::default()
    };
    assert!(why(gray(&tags)).contains("where it is"));
    let tags = Tags {
        at: Some(((0.0, 0.0), (0.0, 1.0))),
        ..Tags::default()
    };
    assert!(why(gray(&tags)).contains("place"));
    let mut plain = Cursor::new(Vec::new());
    TiffEncoder::new(&mut plain)
        .unwrap()
        .write_image::<colortype::Gray8>(8, 8, &data)
        .unwrap();
    assert!(why(plain.into_inner()).contains("coordinates"));
    let tags = Tags {
        no_data: Some("1"),
        ..Tags::default()
    };
    assert!(why(gray(&tags)).contains("nothing"));
    let whole = gray(&Tags::default());
    why(whole[..whole.len() / 2].to_vec());
    why(b"II*\0\xff\xff\xff\xff".to_vec());
    assert!(is_tiff(&whole) && !is_tiff(b"BSB/"));
}

/// The file was written by libtiff (through Pillow): JPEG, which holds colour as `YCbCr`.
#[test]
fn a_jpeg_picture_is_tiled_in_its_colours() {
    let expected = [[200, 30, 30], [30, 160, 60], [40, 60, 190], [128, 128, 128]];
    for bytes in [&include_bytes!("jpeg.tif")[..], include_bytes!("ycbcr.tif")] {
        for (seen, expected) in colours(bytes.to_vec()).iter().zip(expected) {
            let seen: [u8; 3] = seen.unwrap();
            let near = |(&a, b): (&u8, u8)| a.abs_diff(b) <= 4;
            assert!(seen.iter().zip(expected).all(near), "{seen:?} {expected:?}");
        }
    }
}

/// Criterion 5; the fuzz target tries far more. Every byte of a small file in turn is changed.
#[test]
fn a_damaged_file_does_not_panic() {
    let whole = file::<colortype::Gray8>(8, &[1; 64], &Tags::default());
    for at in 0..whole.len() {
        for value in [0, 0x7f, 0xff] {
            let mut bytes = whole.clone();
            bytes[at] = value;
            drop(pyramid(bytes, "map"));
        }
    }
}

#[test]
fn the_keys_name_their_systems() {
    let utm = |number, south| Some(System::Utm(Zone { number, south }));
    assert_eq!(System::of(2, 4326, 0), Some(System::Geographic));
    assert_eq!(System::of(2, 4269, 0), Some(System::Geographic));
    assert_eq!(System::of(1, 0, 3857), Some(System::WebMercator));
    assert_eq!(System::of(1, 0, 32_601), utm(1, false));
    assert_eq!(System::of(1, 0, 32_660), utm(60, false));
    assert_eq!(System::of(1, 0, 32_701), utm(1, true));
    assert_eq!(System::of(1, 0, 32_756), utm(56, true));
    assert_eq!(System::of(1, 0, 26_901), utm(1, false));
    assert_eq!(System::of(1, 0, 26_923), utm(23, false));
    for (model, geographic, projected) in [
        (1, 4326, 0),
        (2, 4267, 3857),
        (3, 4326, 3857),
        (1, 0, 32_600),
        (1, 0, 32_661),
        (1, 0, 26_924),
    ] {
        assert_eq!(System::of(model, geographic, projected), None);
    }
}

#[test]
fn each_system_goes_to_web_mercator_and_back() {
    let near = |(a, b): (f64, f64), (c, d): (f64, f64), within: f64| {
        assert!(
            (a - c).abs() < within && (b - d).abs() < within,
            "{a} {b} not {c} {d}"
        );
    };
    let at = world(-33.0, 151.0);
    for system in [
        System::Geographic,
        System::WebMercator,
        System::Utm(Zone {
            number: 56,
            south: true,
        }),
    ] {
        near(system.to_world(system.of_world(at)), at, 1e-9);
    }
    near(System::Geographic.of_world(at), (151.0, -33.0), 1e-9);
    // The equator and the meridian of Greenwich are the origin, and y grows northwards.
    let half = PI * RADIUS;
    near(System::WebMercator.of_world((0.5, 0.5)), (0.0, 0.0), 1e-6);
    near(System::WebMercator.of_world((1.0, 0.0)), (half, half), 1e-6);
    near(
        System::WebMercator.to_world((-half, -half)),
        (0.0, 1.0),
        1e-9,
    );
}

#[test]
fn a_directory_of_keys_is_read() {
    let directory = [
        1, 1, 0, 3, 1024, 0, 1, 2, 2048, 0, 1, 4326, 3072, 34736, 1, 7,
    ];
    assert_eq!(key(&directory, 1024), 2);
    assert_eq!(key(&directory, 2048), 4326);
    // Held in another tag, so not the value; and one that is not there.
    assert_eq!(key(&directory, 3072), 0);
    assert_eq!(key(&directory, 1025), 0);
    // The first four are the directory's own, not a key.
    assert_eq!(key(&directory, 1), 0);
}

/// A TIFF header and a directory of one entry, the photometric interpretation.
fn header(little: bool, value: u16) -> Vec<u8> {
    let short = |n: u16| {
        if little {
            n.to_le_bytes()
        } else {
            n.to_be_bytes()
        }
    };
    let long = |n: u32| {
        if little {
            n.to_le_bytes()
        } else {
            n.to_be_bytes()
        }
    };
    let mut bytes = if little {
        b"II*\0".to_vec()
    } else {
        b"MM\0*".to_vec()
    };
    bytes.extend(long(8));
    bytes.extend(short(1));
    bytes.extend(short(262));
    bytes.extend(short(3));
    bytes.extend(long(1));
    bytes.extend(short(value));
    bytes.extend([0, 0]);
    bytes
}

#[test]
fn a_palette_is_told_as_grey_in_either_byte_order() {
    for little in [true, false] {
        let mut bytes = header(little, 3);
        assert!(as_numbers(&mut bytes));
        assert_eq!(bytes, header(little, 1));
        for other in [1, 2] {
            let mut bytes = header(little, other);
            assert!(!as_numbers(&mut bytes));
            assert_eq!(bytes, header(little, other));
        }
    }
    assert!(!as_numbers(&mut b"II+\0\x08\0\0\0".to_vec()));
    for short in 0..header(true, 3).len() - 2 {
        assert!(
            !as_numbers(&mut header(true, 3)[..short].to_vec()),
            "{short}"
        );
    }
}

#[test]
fn colour_is_made_from_ycbcr_and_both_kinds_of_tiff_are_known() {
    assert_eq!(rgb(76, 85, 255), [254, 0, 0]);
    assert_eq!(rgb(150, 44, 21), [0, 255, 1]);
    assert_eq!(rgb(29, 255, 107), [0, 0, 254]);
    assert_eq!(rgb(200, 128, 128), [200; 3]);
    for magic in [b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"] {
        assert!(is_tiff(magic));
    }
    assert!(!is_tiff(b"II*"));
}

#[test]
fn a_file_of_points_is_half_a_pixel_north_west_and_a_long_name_is_cut() {
    let points: &[u16] = &[1, 1, 0, 3, 1024, 0, 1, 2, 1025, 0, 1, 2, 2048, 0, 1, 4326];
    let tags = Tags {
        keys: points,
        ..Tags::default()
    };
    let bytes = file::<colortype::Gray8>(8, &[1; 64], &tags);
    let made = pyramid(bytes, &"x".repeat(300)).unwrap().0;
    assert!(
        (made.bounds.north - 48.0005).abs() < 1e-6,
        "{:?}",
        made.bounds
    );
    assert!(
        (made.bounds.west + 123.0005).abs() < 1e-6,
        "{:?}",
        made.bounds
    );
    assert_eq!((made.number.len(), made.name.len()), (200, 200));
}

/// Sets the value of a short or long tag of a little-endian file's first directory.
fn set(bytes: &mut [u8], tag: u16, value: u32) {
    let start = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let entries = u16::from_le_bytes(bytes[start..start + 2].try_into().unwrap());
    let at = (0..usize::from(entries))
        .map(|entry| start + 2 + 12 * entry)
        .find(|&at| bytes[at..at + 2] == tag.to_le_bytes())
        .unwrap();
    // As a long, which holds any value.
    bytes[at + 2..at + 4].copy_from_slice(&4_u16.to_le_bytes());
    bytes[at + 8..at + 12].copy_from_slice(&value.to_le_bytes());
}

/// Criteria 4 and 5: what the decoder would allocate or multiply without a limit is refused before
/// it reads the file.
#[test]
fn sizes_the_decoder_does_not_bound_are_refused() {
    let whole = file::<colortype::Gray8>(8, &[1; 64], &Tags::default());
    // ImageWidth, ImageLength, SamplesPerPixel and RowsPerStrip.
    for (tag, value) in [(256, u32::MAX), (257, u32::MAX), (277, 5)] {
        let mut bytes = whole.clone();
        set(&mut bytes, tag, value);
        assert!(why(bytes).contains("limit"), "{tag}");
    }
    // A tile far wider than any picture: tags of tiles in place of two of the strips'.
    for (tag, value) in [(322, 0xFFFF_FFF0), (323, 0xFFFF_FFF0)] {
        let mut bytes = whole.clone();
        let start = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let at = start + 2;
        bytes[at..at + 2].copy_from_slice(&u16::to_le_bytes(tag));
        bytes[at + 2..at + 4].copy_from_slice(&4_u16.to_le_bytes());
        bytes[at + 4..at + 8].copy_from_slice(&1_u32.to_le_bytes());
        bytes[at + 8..at + 12].copy_from_slice(&u32::to_le_bytes(value));
        assert!(why(bytes).contains("limit"), "{tag}");
    }
}

/// Criterion 5: a picture far smaller than a tile's pixel is refused, not a panic.
#[test]
fn a_picture_too_small_to_be_seen_does_not_panic() {
    let tags = Tags {
        at: Some(((0.0, 0.0), (1e-13, 1e-13))),
        ..Tags::default()
    };
    drop(pyramid(file::<colortype::Gray8>(8, &[1; 64], &tags), "map"));
}

/// Criterion 4: samples after the colour that are not alpha, and `YCbCr` that is not in JPEG.
#[test]
fn other_kinds_of_samples_are_refused() {
    // ExtraSamples: unspecified.
    let tags = Tags {
        extra: Some(0),
        ..Tags::default()
    };
    let rgba = file::<colortype::RGBA8>(8, &[1; 256], &tags);
    assert!(why(rgba).contains("not read"));
    let mut ycbcr = file::<colortype::RGB8>(8, &[1; 192], &Tags::default());
    set_short(&mut ycbcr, 262, 6);
    assert!(why(ycbcr).contains("not read"));
}

fn set_short(bytes: &mut [u8], tag: u16, value: u16) {
    set(bytes, tag, u32::from(value));
    let start = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let entries = u16::from_le_bytes(bytes[start..start + 2].try_into().unwrap());
    for entry in 0..usize::from(entries) {
        let at = start + 2 + 12 * entry;
        if bytes[at..at + 2] == tag.to_le_bytes() {
            bytes[at + 2..at + 4].copy_from_slice(&3_u16.to_le_bytes());
        }
    }
}

/// Criterion 1: some old writers give a palette values of 8 bits, not 16.
#[test]
fn a_palette_of_8_bit_values_keeps_its_colours() {
    let mut map = vec![0_u16; 768];
    (map[1], map[257], map[513]) = (40, 50, 60);
    let tags = Tags {
        map: Some(&map),
        ..Tags::default()
    };
    let mut bytes = file::<colortype::Gray8>(32, &four([[1]; 4]), &tags);
    set_short(&mut bytes, 262, 3);
    assert_eq!(colours(bytes), [Some([40, 50, 60]); 4]);
}

// SPEC-0240, criterion 6: a palette picture in a BigTIFF file.
#[test]
fn a_palette_picture_in_a_bigtiff_has_its_colours() {
    let mut map = vec![0_u16; 768];
    for (number, colour) in [[10, 20, 30], [40, 50, 60]].iter().enumerate() {
        for (part, &value) in colour.iter().enumerate() {
            map[part * 256 + number] = value << 8;
        }
    }
    let data = four([[0], [1], [0], [1]]);
    let mut bytes = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new_big(&mut bytes).unwrap();
    let mut image = encoder.new_image::<colortype::Gray8>(32, 8).unwrap();
    let directory = image.encoder();
    directory
        .write_tag(Tag::GeoKeyDirectoryTag, GEOGRAPHIC)
        .unwrap();
    let tie = [0.0, 0.0, 0.0, -123.0, 48.0, 0.0];
    directory
        .write_tag(Tag::ModelTiepointTag, &tie[..])
        .unwrap();
    directory
        .write_tag(Tag::ModelPixelScaleTag, &[0.001, 0.001, 0.0][..])
        .unwrap();
    directory.write_tag(Tag::ColorMap, &map[..]).unwrap();
    image.write_data(&data).unwrap();
    let mut bytes = bytes.into_inner();
    // The encoder writes no palette pictures: say it is one.
    let entry = bytes
        .windows(12)
        .position(|w| w == [6, 1, 3, 0, 1, 0, 0, 0, 0, 0, 0, 0])
        .unwrap();
    bytes[entry + 12] = 3;
    let (first, second) = (Some([10, 20, 30]), Some([40, 50, 60]));
    assert_eq!(colours(bytes), [first, second, first, second]);
}

/// A classic TIFF of 32 by 8 RGB pixels stored plane by plane, which the encoder does not write.
fn plane_by_plane(planes: [Vec<u8>; 3]) -> Vec<u8> {
    let mut bytes = b"II*\0\0\0\0\0".to_vec();
    let mut put = |bytes: &mut Vec<u8>, data: &[u8]| {
        let at = bytes.len() as u32;
        bytes.extend(data);
        at
    };
    let longs = |values: [u32; 3]| values.map(u32::to_le_bytes).concat();
    let doubles = |values: &[f64]| {
        values
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>()
    };
    let offsets = planes.each_ref().map(|plane| put(&mut bytes, plane));
    let bits = put(&mut bytes, &[8, 0, 8, 0, 8, 0]);
    let offsets = put(&mut bytes, &longs(offsets));
    let counts = put(&mut bytes, &longs([256; 3]));
    let scale = put(&mut bytes, &doubles(&[0.001, 0.001, 0.0]));
    let tie = put(&mut bytes, &doubles(&[0.0, 0.0, 0.0, -123.0, 48.0, 0.0]));
    let keys: Vec<u8> = GEOGRAPHIC.iter().flat_map(|k| k.to_le_bytes()).collect();
    let keys = put(&mut bytes, &keys);
    // Tag, type, count and value or where it is.
    let entries: [(u16, u16, u32, u32); 13] = [
        (256, 3, 1, 32),
        (257, 3, 1, 8),
        (258, 3, 3, bits),
        (259, 3, 1, 1),
        (262, 3, 1, 2),
        (273, 4, 3, offsets),
        (277, 3, 1, 3),
        (278, 3, 1, 8),
        (279, 4, 3, counts),
        (284, 3, 1, 2),
        (33550, 12, 3, scale),
        (33922, 12, 6, tie),
        (34735, 3, GEOGRAPHIC.len() as u32, keys),
    ];
    let directory = bytes.len() as u32;
    bytes.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, count, value) in entries {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(kind.to_le_bytes());
        bytes.extend(count.to_le_bytes());
        bytes.extend(value.to_le_bytes());
    }
    bytes.extend([0; 4]);
    bytes[4..8].copy_from_slice(&directory.to_le_bytes());
    bytes
}

// SPEC-0240, criterion 7: a picture stored plane by plane.
#[test]
fn a_picture_stored_plane_by_plane_has_its_colours() {
    let rgb = [[10, 20, 30], [40, 50, 60], [70, 80, 90], [1, 2, 3]];
    let plane = |part: usize| four(rgb.map(|colour| [colour[part]]));
    let bytes = plane_by_plane([plane(0), plane(1), plane(2)]);
    assert_eq!(colours(bytes), rgb.map(Some));
}
