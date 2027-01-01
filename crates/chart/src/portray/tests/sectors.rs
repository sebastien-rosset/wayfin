//! SPEC-0279. The picture of these tests is 100 pixels a degree, about 1:4,200,000.

use engine_api::{ChartLayer, ChartPicture, ChartPictureRequest, Palette};

use super::{colours, drawn, made, pixel, point, request, rules_of};
use crate::model::{Class, Values};
use crate::pieces::Shape;
use crate::portray::instructions::{self, Draw};

const STYLE: &str = "LineStyle:_simple_,,1,CHBLK;LineInstruction:_simple_;";

/// A picture of a light at 2° east, half a degree north: pixel (200, 50).
fn picture(instructions: &str, ask: impl FnOnce(&mut ChartPictureRequest)) -> ChartPicture {
    let directory = rules_of(&format!(
        "for _, id in ipairs(HostGetFeatureIDs()) do \
         HostPortrayalEmit(id, 'ViewingGroup:27070;{instructions}', '') end"
    ));
    let mut request = request();
    request.catalogue.clone_from(&directory);
    ask(&mut request);
    let light = made(
        Class::Light,
        "LightSectored",
        Shape::Point(point(2.0, 0.5)),
        Values::default(),
    );
    let picture = drawn(&[light], &request).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
    picture
}

fn black(picture: &ChartPicture, x: u32, y: u32) -> bool {
    pixel(picture, x, y) == colours(Palette::Day).0["CHBLK"]
}

/// SPEC-0279, criterion 1. Ten millimetres are 37.8 pixels.
#[test]
fn a_ray_goes_from_the_point_at_its_bearing() {
    let east = picture(
        &format!("AugmentedRay:GeographicCRS,90,LocalCRS,10;{STYLE}"),
        |_| {},
    );
    assert!(black(&east, 201, 50) && black(&east, 236, 50));
    assert!(!black(&east, 240, 50) && !black(&east, 180, 50));
    // The light has something in the picture.
    assert_eq!(east.features_drawn, 1);
    let south = picture(
        &format!("AugmentedRay:GeographicCRS,180,LocalCRS,10;{STYLE}"),
        |_| {},
    );
    assert!(black(&south, 200, 86) && !black(&south, 200, 20));
    // A tenth of a degree of latitude on the ground is ten pixels.
    let ground = picture(
        &format!("AugmentedRay:GeographicCRS,270,GeographicCRS,11132;{STYLE}"),
        |_| {},
    );
    assert!(black(&ground, 191, 50) && !black(&ground, 187, 50));
}

/// SPEC-0279, criterion 2.
#[test]
fn an_arc_goes_clockwise_from_its_start() {
    // A quarter from east to south, 20 mm or 75.6 pixels out: on the picture only near east.
    let arc = picture(
        &format!("ArcByRadius:0,0,10,90,90;AugmentedPath:LocalCRS,GeographicCRS,LocalCRS;{STYLE}"),
        |_| {},
    );
    // East, south east and south of the point.
    assert!(black(&arc, 237, 51) && black(&arc, 226, 76) && black(&arc, 201, 87));
    // West, north and north east.
    assert!(!black(&arc, 162, 50) && !black(&arc, 200, 12) && !black(&arc, 226, 23));
    let twice = picture(
        "ArcByRadius:0,0,10,0,360;AugmentedPath:LocalCRS,LocalCRS,LocalCRS;\
         LineStyle:_simple_,,2,CHBLK;LineInstruction:_simple_;\
         LineStyle:_simple_,,0.5,CHWHT;LineInstruction:_simple_",
        |_| {},
    );
    // The later colour lies in the middle of the earlier.
    assert!(!black(&twice, 237, 50) && black(&twice, 234, 50));
}

/// SPEC-0279, criterion 3.
#[test]
fn a_cleared_ray_is_not_drawn_again() {
    let cleared = picture(
        &format!("AugmentedRay:GeographicCRS,90,LocalCRS,10;ClearGeometry;{STYLE}"),
        |_| {},
    );
    assert!(!black(&cleared, 220, 50));
}

/// SPEC-0279, criterion 4.
#[test]
fn a_figure_that_cannot_be_read_is_counted() {
    for (instructions, name) in [
        (
            "AugmentedRay:GeographicCRS,90,PortrayalCRS,10",
            "AugmentedRay",
        ),
        ("AugmentedRay:GeographicCRS,nan,LocalCRS,10", "AugmentedRay"),
        ("ArcByRadius:0,0,-1,0,90", "ArcByRadius"),
        (
            "ArcByRadius:0,0,10,0,90;AugmentedPath:LocalCRS,LocalCRS,GeographicCRS",
            "AugmentedPath",
        ),
    ] {
        let bad = picture(&format!("{instructions};{STYLE}"), |_| {});
        assert_eq!(bad.left_out.get(name), Some(&1), "{instructions}");
        assert!(!black(&bad, 220, 50), "{instructions}");
    }
}

/// SPEC-0279, criterion 5.
#[test]
fn hidden_lights_have_no_sectors() {
    let hidden = picture(
        &format!("AugmentedRay:GeographicCRS,90,LocalCRS,10;{STYLE}"),
        |request| request.hidden = vec![ChartLayer::Lights],
    );
    assert!(!black(&hidden, 220, 50));
}

/// SPEC-0279, criterion 2: the centre of an arc is right of the point and above it.
#[test]
fn an_arc_is_about_its_centre() {
    // 10 mm right and 5 mm above (200, 50) is (237.8, 31.1); the radius is 7.6 pixels.
    let arc = picture(
        &format!("ArcByRadius:10,5,2,0,360;AugmentedPath:LocalCRS,LocalCRS,LocalCRS;{STYLE}"),
        |_| {},
    );
    for (x, y) in [(245, 31), (230, 31), (237, 23), (237, 38)] {
        assert!(black(&arc, x, y), "{x} {y}");
    }
    assert!(!black(&arc, 200, 50) && !black(&arc, 162, 69));
}

/// A path holds no more than 64 arcs, and the rest are counted.
#[test]
fn a_path_takes_so_many_arcs() {
    let read = |arcs: usize| instructions::read(&"ArcByRadius:0,0,1,0,90;".repeat(arcs)).left_out;
    assert!(read(64).is_empty());
    assert_eq!(read(65)["ArcByRadius"], 1);
}

/// SPEC-0279, criterion 5: the sectors alone are hidden, and the light stays.
#[test]
fn hidden_sectors_leave_the_light() {
    let text = format!("AugmentedRay:GeographicCRS,90,LocalCRS,10;{STYLE}ClearGeometry;{STYLE}");
    let hidden = picture(&text, |request| {
        request.hidden = vec![ChartLayer::LightSectors]
    });
    assert!(!black(&hidden, 220, 50));
    // The flare of the light is of the lights layer only.
    let read = instructions::read(
        "ViewingGroup:27070;PointInstruction:LIGHTS81;\
         AugmentedRay:GeographicCRS,90,LocalCRS,10;LineStyle:_simple_,,1,CHBLK;\
         LineInstruction:_simple_",
    );
    let sectors = instructions::bit(ChartLayer::LightSectors);
    let of_sectors: Vec<bool> = read
        .draws
        .iter()
        .map(|draw| match draw {
            Draw::Symbol(place, _) | Draw::Augmented(place, ..) => place.layers & sectors != 0,
            _ => false,
        })
        .collect();
    assert_eq!(of_sectors, [false, true]);
}
