//! SPEC-0321, criteria 1 to 3.

use engine_api::{ChartLayer, ChartPictureRequest, DisplayCategory};

use super::super::catalogue::Catalogue;
use super::super::host;
use super::{catalogue, drawn, land, request, rules_of};

/// A picture of one square of land, drawn by a rule that gives `body`.
fn picture(body: &str, ask: impl FnOnce(&mut ChartPictureRequest)) -> super::Painted {
    let directory = rules_of(&format!(
        "for _, id in ipairs(HostGetFeatureIDs()) do HostPortrayalEmit(id, '{body}', '') end"
    ));
    let mut request = request();
    request.catalogue.clone_from(&directory);
    ask(&mut request);
    let picture = drawn(&[land(0.0)], &request).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
    picture
}

/// SPEC-0321, criterion 1.
#[test]
fn a_category_draws_what_its_display_mode_holds() {
    use DisplayCategory::{All, Base, Standard};
    // A viewing group, and whether base, standard and all draw it. The catalogue has 12010 in its
    // base mode, 22010 in the standard and 33010 in the other; 90000 and 21 are in no mode.
    for (groups, shown) in [
        ("12010", [true, true, true]),
        ("22010", [false, true, true]),
        ("33010", [false, false, true]),
        ("90000", [true, true, true]),
        ("21,12010", [true, true, true]),
        ("21,22010", [false, true, true]),
        ("23,33010", [false, false, true]),
    ] {
        for (category, shown) in [Base, Standard, All].into_iter().zip(shown) {
            let picture = picture(
                &format!("ViewingGroup:{groups};ColorFill:LANDA"),
                |request| {
                    request.category = category;
                    request.hidden.clear();
                },
            );
            let context = format!("{groups} in {category:?}");
            assert_eq!(picture.features_drawn, usize::from(shown), "{context}");
            let left = picture.left_out.get("DisplayCategory").copied();
            assert_eq!(left, (!shown).then_some(1), "{context}");
        }
    }
    // A new request draws everything.
    assert_eq!(request().category, All);
}

/// SPEC-0321, criterion 2.
#[test]
fn a_text_layer_hides_its_viewing_groups() {
    let layers: [(ChartLayer, &[u32]); 5] = [
        (ChartLayer::ContourLabels, &[90030, 90031]),
        (ChartLayer::ImportantText, &[11]),
        (ChartLayer::Names, &[21, 26, 29]),
        (ChartLayer::LightDescriptions, &[23]),
        (ChartLayer::OtherText, &[24, 25, 27, 28, 30, 32]),
    ];
    for (layer, groups) in layers {
        for group in groups {
            // The text and the fill are two drawings of one feature.
            let body = format!(
                "ViewingGroup:12010;ColorFill:LANDA;ViewingGroup:{group},12010;FontColor:CHBLK;TextInstruction:abc"
            );
            let shown = picture(&body, |_| {});
            let hidden = picture(&body, |request| request.hidden = vec![layer]);
            assert_eq!(hidden.features_drawn, 1, "{group}");
            assert_eq!(hidden.shapes.len() + 1, shown.shapes.len(), "{group}");
            let other = picture(&body, |request| request.hidden = vec![ChartLayer::Lights]);
            assert_eq!(other.shapes, shown.shapes, "{group}");
        }
    }
}

/// SPEC-0321, criterion 3.
#[test]
fn the_rules_are_told_the_display_settings() {
    let read = Catalogue::open(&catalogue(), engine_api::Palette::Day).unwrap();
    let told = |request: &ChartPictureRequest| {
        host::parameters(&read, request)
            .into_iter()
            .map(|[id, _, value]| (id, value))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let mut request = request();
    let names = [
        "PlainBoundaries",
        "SimplifiedSymbols",
        "FullLightLines",
        "ShallowWaterDangers",
    ];
    let values =
        |told: &std::collections::BTreeMap<String, String>| names.map(|name| told[name].clone());
    assert_eq!(values(&told(&request)), ["true", "false", "false", "true"]);
    request.plain_boundaries = Some(false);
    request.simplified_symbols = Some(true);
    request.full_light_lines = Some(true);
    request.shallow_water_dangers = Some(false);
    assert_eq!(values(&told(&request)), ["false", "true", "true", "false"]);
}
