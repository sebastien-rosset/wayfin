//! Tests of portrayal (SPEC-0270), with the IHO catalogue of `third-party-data`.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use engine_api::{ChartPicture, ChartPictureError, ChartPictureRequest, Distance, Palette};
use geodesy::Position;
use proptest::prelude::*;

use super::catalogue::colours_of;
use super::instructions::{self, Draw, Plane};
use super::{Colours, draw};
use crate::model::{Attribute, Class, Code, FeatureId, Value, Values};
use crate::pieces::{Piece, Point, Shape, Topology};
use crate::portray::canvas::paint::Painter;
use crate::query::Stored;
use crate::record::Record;

mod associations;
mod currents;
mod dates;
mod edges;
mod failures;
mod layers;
mod line_styles;
mod old_names;
mod overscale;
mod patterns;
mod quality;
mod scale;
mod sectors;
mod several;
mod symbols;
mod text;

fn catalogue() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../third-party-data/iho/s101-portrayal-catalogue-2.0.0")
}

fn colours(palette: Palette) -> Colours {
    let text = std::fs::read_to_string(catalogue().join("ColorProfiles/colorProfile.xml")).unwrap();
    colours_of(&text, palette).unwrap()
}

/// A feature as the store would give it.
struct Made {
    class: Class,
    record: Record,
    pieces: Vec<Piece>,
}

fn point(longitude: f64, latitude: f64) -> Point {
    Point::new(Position::from_degrees(latitude, longitude).unwrap())
}

fn made(class: Class, name: &str, shape: Shape, values: Values) -> Made {
    Made {
        class,
        record: Record {
            id: FeatureId {
                agency: 1,
                number: 1,
                subdivision: 1,
            },
            source: Code::Number(0),
            name: name.into(),
            values,
            attributes: Vec::new(),
            written: Vec::new(),
            links: Vec::new(),
            qualities: Vec::new(),
        },
        pieces: vec![Piece {
            shape,
            quality: crate::model::Quality::default(),
        }],
    }
}

/// A square from `west` to `east` degrees of longitude, from the equator one degree north.
fn square(west: f64, east: f64) -> Shape {
    Shape::Area(vec![vec![
        point(west, 0.0),
        point(east, 0.0),
        point(east, 1.0),
        point(west, 1.0),
    ]])
}

fn depth_area(west: f64, from: f64, to: f64) -> Made {
    let values = Values {
        depth_from: Value::Given(from),
        depth_to: Value::Given(to),
        ..Values::default()
    };
    made(
        Class::DepthArea,
        "DepthArea",
        square(west, west + 1.0),
        values,
    )
}

fn land(west: f64) -> Made {
    made(
        Class::Land,
        "LandArea",
        square(west, west + 1.0),
        Values::default(),
    )
}

fn coastline() -> Made {
    let line = Shape::Line(vec![point(0.0, 0.5), point(4.0, 0.5)]);
    made(Class::Coastline, "Coastline", line, Values::default())
}

fn drawn(features: &[Made], request: &ChartPictureRequest) -> Result<Painted, ChartPictureError> {
    let stored: Vec<Stored<'_>> = features
        .iter()
        .enumerate()
        .map(|(place, one)| Stored {
            cell: "TEST",
            place,
            class: one.class,
            record: &one.record,
            pieces: &one.pieces,
        })
        .collect();
    draw(&stored, &Topology::default(), request).map(Painted::of)
}

/// A picture with the tests' painting of it.
#[derive(Debug, PartialEq)]
struct Painted {
    picture: ChartPicture,
    png: Vec<u8>,
}

impl Painted {
    fn of(picture: ChartPicture) -> Self {
        let png = Painter::of(&picture).png().unwrap();
        Self { picture, png }
    }
}

impl std::ops::Deref for Painted {
    type Target = ChartPicture;

    fn deref(&self) -> &ChartPicture {
        &self.picture
    }
}

/// A request for four degrees by one, 400 pixels wide, with a safety contour of 5 m.
fn request() -> ChartPictureRequest {
    let mut request = ChartPictureRequest::new("TEST", catalogue());
    request.area = Some(engine_api::Area {
        south: 0.0,
        north: 1.0,
        west: 0.0,
        east: 4.0,
    });
    request.width = 400;
    request.safety_contour = Some(Distance::from_metres(5.0));
    request
}

/// The rows of a PNG as the canvas writes it: unfiltered, each after a filter byte.
fn rows(picture: &Painted) -> Vec<u8> {
    let mut data = Vec::new();
    let mut rest = &picture.png[8..];
    while rest.len() >= 12 {
        let length = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        if &rest[4..8] == b"IDAT" {
            flate2::read::ZlibDecoder::new(&rest[8..8 + length])
                .read_to_end(&mut data)
                .unwrap();
        }
        rest = &rest[12 + length..];
    }
    data
}

/// The red, green and blue of a pixel.
fn pixel(picture: &Painted, x: u32, y: u32) -> [u8; 3] {
    let at = y as usize * (picture.width as usize * 3 + 1) + 1 + x as usize * 3;
    rows(picture)[at..at + 3].try_into().unwrap()
}

/// The colour in the middle of the square that starts at `west`, a quarter down.
fn colour_at(picture: &Painted, west: u32) -> [u8; 3] {
    pixel(picture, west * 100 + 50, 25)
}

/// SPEC-0270, criterion 1.
#[test]
fn instructions_are_read_and_the_rest_is_counted() {
    let read = instructions::read(
        "ViewingGroup:13030;DrawingPriority:3;DisplayPlane:OverRadar;ColorFill:DEPVS;\
         Dash:0,3.6;LineStyle:_simple_,5.4,0.32,CSTLN;LineInstruction:_simple_;\
         PointInstruction:BOYCAR01;CoverageFill:abc;FontColor:CHBLK;AreaFillReference:DIAMOND1;\
         SpatialReference:Curve/1;LineInstruction:_simple_;ClearGeometry;LineInstruction:NAMED01",
    );
    assert_eq!(read.draws.len(), 5);
    assert!(matches!(&read.draws[4], Draw::Styled(_, name, _) if name == "NAMED01"));
    assert!(matches!(&read.draws[3], Draw::Pattern(_, name) if name == "DIAMOND1"));
    assert!(matches!(&read.draws[2], Draw::Symbol(_, symbol) if symbol.name == "BOYCAR01"));
    let Draw::Fill(place, colour, transparency) = &read.draws[0] else {
        panic!("{read:?}");
    };
    assert_eq!(
        (place.plane, place.priority, place.viewing_group),
        (Plane::OverRadar, 3, 13030)
    );
    assert_eq!((colour.as_str(), *transparency), ("DEPVS", 0.0));
    let Draw::Line(_, style) = &read.draws[1] else {
        panic!("{read:?}");
    };
    assert_eq!(style.dash, Some((3.6, 5.4)));
    assert_eq!((style.width, style.colour.as_str()), (0.32, "CSTLN"));
    let left_out: Vec<(&str, usize)> = read
        .left_out
        .iter()
        .map(|(n, &c)| (n.as_str(), c))
        .collect();
    assert_eq!(left_out, [("CoverageFill", 1), ("LineInstruction", 1)]);
}

proptest! {
    /// SPEC-0270, criterion 2.
    #[test]
    fn any_text_is_read_without_a_panic(text in "\\PC*", marked in "[<>/a-z=\"; :,.0-9-]*") {
        for text in [text, marked] {
            let _ = instructions::read(&text);
            let _ = colours_of(&text, Palette::Day);
            let _ = super::catalogue::parameters_of(&text);
        }
    }
}

/// SPEC-0270, criterion 2.
#[test]
fn a_damaged_colour_profile_is_refused() {
    let why = colours_of("<cp><palette name=\"Day\">", Palette::Day).unwrap_err();
    assert!(!why.is_empty());
    assert!(colours_of("<cp></cp>", Palette::Day).is_err());
}

/// SPEC-0270, criteria 3 and 6.
#[test]
fn the_rules_colour_water_by_the_safety_contour_and_land() {
    let features = [
        depth_area(0.0, 0.0, 2.0),
        depth_area(1.0, 10.0, 20.0),
        land(2.0),
    ];
    let day = colours(Palette::Day);
    let picture = drawn(&features, &request()).unwrap();
    assert_eq!((picture.width, picture.height), (400, 100));
    assert_eq!(picture.features_drawn, 3);
    assert_eq!(picture.rules_failed, 0);
    assert_eq!(colour_at(&picture, 0), day.0["DEPVS"]);
    assert_eq!(colour_at(&picture, 1), day.0["DEPDW"]);
    assert_eq!(colour_at(&picture, 2), day.0["LANDA"]);
    // Nothing is charted in the fourth degree.
    assert_eq!(colour_at(&picture, 3), day.0["NODTA"]);
}

/// SPEC-0270, criteria 3 and 8.
#[test]
fn another_safety_contour_shades_or_palette_changes_the_picture() {
    let features = [depth_area(0.0, 10.0, 20.0)];
    let mut request = request();
    request.safety_contour = Some(Distance::from_metres(15.0));
    let shallow = drawn(&features, &request).unwrap();
    assert_eq!(colour_at(&shallow, 0), colours(Palette::Day).0["DEPVS"]);
    request.four_shades = Some(true);
    request.shallow_contour = Some(Distance::from_metres(5.0));
    request.deep_contour = Some(Distance::from_metres(30.0));
    let four = drawn(&features, &request).unwrap();
    assert_eq!(colour_at(&four, 0), colours(Palette::Day).0["DEPMS"]);
    request.palette = Palette::Night;
    let night = drawn(&features, &request).unwrap();
    assert_eq!(colour_at(&night, 0), colours(Palette::Night).0["DEPMS"]);
}

/// SPEC-0270, criteria 3 and 6: the coastline is drawn over the land, which has a lower priority.
#[test]
fn a_later_priority_lies_over_an_earlier_one() {
    let mut features = vec![coastline(), land(0.0)];
    features[0].record.attributes = vec![Attribute {
        code: Code::Name("categoryOfCoastline".into()),
        text: "6".to_owned(),
        national: false,
    }];
    let picture = drawn(&features, &request()).unwrap();
    let day = colours(Palette::Day);
    // The line is thin and softened, so its pixels are a mix of its colour and the land's.
    let on_line = (49..=50).any(|y| (0..100).any(|x| pixel(&picture, x, y) != day.0["LANDA"]));
    assert!(on_line, "the land hides the coastline");
    assert_eq!(colour_at(&picture, 0), day.0["LANDA"]);
}

/// SPEC-0270, criterion 4.
#[test]
fn a_feature_the_rules_cannot_portray_is_counted() {
    let strange = made(
        Class::Land,
        "NoSuchFeature",
        square(1.0, 2.0),
        Values::default(),
    );
    let picture = drawn(&[land(0.0), strange], &request()).unwrap();
    assert_eq!(picture.rules_failed, 1);
    assert_eq!(colour_at(&picture, 0), colours(Palette::Day).0["LANDA"]);
}

/// A catalogue whose rules are `body`, run once.
fn rules_of(body: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let directory = std::env::temp_dir().join(format!(
        "portray-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(directory.join("Rules")).unwrap();
    std::fs::create_dir_all(directory.join("ColorProfiles")).unwrap();
    for file in ["portrayal_catalogue.xml", "ColorProfiles/colorProfile.xml"] {
        std::fs::copy(catalogue().join(file), directory.join(file)).unwrap();
    }
    let main = format!(
        "function PortrayalCreateContextParameter() end\n\
         function PortrayalInitializeContextParameters() end\n\
         function PortrayalMain() {body}\n return true end\n"
    );
    std::fs::write(directory.join("Rules/main.lua"), main).unwrap();
    directory
}

/// SPEC-0270, criterion 5.
#[test]
fn rules_cannot_reach_outside_or_go_on_without_end() {
    for body in [
        "io.open('/etc/hostname')",
        "os.execute('true')",
        "dofile('/etc/hostname')",
        "load('return 1')()",
        "require('../main')",
        "while true do end",
        // Catching the end does not put it off.
        "while true do pcall(function() while true do end end) end",
        "local t = {} while true do t[#t + 1] = string.rep('x', 1000000) .. #t end",
    ] {
        let directory = rules_of(body);
        let mut request = request();
        request.catalogue.clone_from(&directory);
        let refused = drawn(&[land(0.0)], &request).unwrap_err();
        assert!(
            matches!(refused, ChartPictureError::Rules(_)),
            "{body}: {refused:?}"
        );
        std::fs::remove_dir_all(directory).unwrap();
    }
}

/// SPEC-0270, criterion 9.
#[test]
fn a_directory_without_rules_and_a_size_out_of_range_are_refused() {
    let mut without = request();
    without.catalogue = std::env::temp_dir();
    assert!(matches!(
        drawn(&[land(0.0)], &without),
        Err(ChartPictureError::Catalogue(_))
    ));
    for width in [15, 4097] {
        let mut request = request();
        request.width = width;
        assert_eq!(drawn(&[land(0.0)], &request), Err(ChartPictureError::Size));
    }
    // An area that would be higher than the most.
    let mut tall = request();
    tall.area = Some(engine_api::Area {
        south: -80.0,
        north: 80.0,
        west: 0.0,
        east: 1.0,
    });
    assert_eq!(drawn(&[land(0.0)], &tall), Err(ChartPictureError::Size));
    // Nothing to take the area from.
    let mut empty = request();
    empty.area = None;
    assert_eq!(drawn(&[], &empty), Err(ChartPictureError::Size));
}

/// SPEC-0270, criterion 3: the colours and the defaults are those of the catalogue's files.
#[test]
fn the_colours_and_parameters_are_read_from_the_catalogue() {
    let day = colours(Palette::Day);
    assert_eq!(day.0["CHBLK"], [0, 0, 0]);
    assert_eq!(day.0["LANDA"], [191, 190, 143]);
    let text = std::fs::read_to_string(catalogue().join("portrayal_catalogue.xml")).unwrap();
    let parameters = super::catalogue::parameters_of(&text).unwrap();
    let safety = parameters.iter().find(|p| p.id == "SafetyContour").unwrap();
    assert_eq!(
        (safety.kind.as_str(), safety.default.as_str()),
        ("Double", "30")
    );
}

/// SPEC-0273, criteria 3 to 5: what places a symbol is read, and cleared with the geometry.
#[test]
fn the_place_of_a_symbol_is_read() {
    let read = instructions::read(
        "AugmentedPoint:GeographicCRS,7,-3;LocalOffset:1,2;Rotation:LineCRS,90;\
         ScaleFactor:2;LinePlacement:Relative,0.25;PointInstruction:A;ClearGeometry;\
         Rotation:PortrayalCRS,45;ScaleFactor:0;LinePlacement:Absolute,3;PointInstruction:B;\
         AugmentedPoint:PortrayalCRS,1,1;PointInstruction:C;ClearGeometry;\
         AugmentedRay:GeographicCRS,1,PortrayalCRS,2;PointInstruction:D;ClearGeometry;\
         ScaleFactor:101;PointInstruction:E;PointInstruction:",
    );
    let symbols: Vec<_> = read
        .draws
        .iter()
        .filter_map(|draw| match draw {
            Draw::Symbol(_, symbol) => Some(symbol),
            _ => None,
        })
        .collect();
    let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["A", "B", "E"]);
    let [a, b, e] = symbols[..] else {
        panic!("{read:?}");
    };
    assert_eq!((a.at, a.offset), (Some((7.0, -3.0)), (1.0, 2.0)));
    assert_eq!(
        (a.rotation, a.along, a.scale, a.place),
        (90.0, true, 2.0, 0.25)
    );
    assert_eq!(
        (b.at, b.rotation, b.along, b.scale, b.place),
        (None, 45.0, false, 1.0, 0.5)
    );
    assert_eq!(e.scale, 1.0);
    assert_eq!(read.left_out["PointInstruction"], 3);
}
