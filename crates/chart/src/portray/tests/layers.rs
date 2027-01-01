//! SPEC-0278, criteria 1 to 5. The picture of these tests is about 1:4,200,000.

use engine_api::{ChartLayer, ChartPictureRequest};

use super::{drawn, land, made, point, request, rules_of};
use crate::model::{Class, Values};
use crate::pieces::Shape;

const FIGURE: &str = r#"<svg><path d="M -1,-1 L 1,-1 L 1,1 L -1,1 Z" class="fCHBLK"/></svg>"#;

/// A picture of the features with rules that give `body` for each.
fn picture(
    features: &[super::Made],
    body: &str,
    ask: impl FnOnce(&mut ChartPictureRequest),
) -> super::Painted {
    let directory = rules_of(&format!(
        "for _, id in ipairs(HostGetFeatureIDs()) do HostPortrayalEmit(id, {body}, '') end"
    ));
    std::fs::create_dir_all(directory.join("Symbols")).unwrap();
    std::fs::write(directory.join("Symbols/FIGURE.svg"), FIGURE).unwrap();
    let mut request = request();
    request.catalogue.clone_from(&directory);
    ask(&mut request);
    let picture = drawn(features, &request).unwrap();
    std::fs::remove_dir_all(directory).unwrap();
    picture
}

/// SPEC-0278, criteria 1 and 2.
#[test]
fn a_hidden_layer_is_not_drawn() {
    let layers = [
        (ChartLayer::Soundings, "33010"),
        (ChartLayer::Lights, "27070"),
        (ChartLayer::Information, "90020"),
        (ChartLayer::Information, "27070,90021"),
        (ChartLayer::Information, "90022"),
        (ChartLayer::Information, "90020,90021"),
        (ChartLayer::RestrictedAreas, "26010"),
        (ChartLayer::RestrictedAreas, "26040"),
        (ChartLayer::CautionAreas, "26150"),
        (ChartLayer::ShallowPattern, "90000"),
        (ChartLayer::DataQuality, "90010"),
    ];
    for (layer, groups) in layers {
        let body = format!("'ViewingGroup:{groups};ColorFill:LANDA'");
        let shown = picture(&[land(0.0)], &body, |request| request.hidden.clear());
        assert_eq!(shown.features_drawn, 1, "{groups}");
        let hidden = picture(&[land(0.0)], &body, |request| request.hidden = vec![layer]);
        assert_eq!(hidden.features_drawn, 0, "{groups}");
    }
    // Asked twice, it is still hidden; another layer stays.
    let body = "'ViewingGroup:27070;ColorFill:LANDA'";
    let twice = picture(&[land(0.0)], body, |request| {
        request.hidden = vec![ChartLayer::Lights, ChartLayer::Lights];
    });
    assert_eq!(twice.features_drawn, 0);
    let other = picture(&[land(0.0)], body, |request| {
        request.hidden = vec![ChartLayer::Soundings];
    });
    assert_eq!(other.features_drawn, 1);
    let kept = picture(
        &[land(0.0)],
        "'ViewingGroup:12010;ColorFill:LANDA'",
        |request| {
            request.hidden = vec![
                ChartLayer::Soundings,
                ChartLayer::Lights,
                ChartLayer::Information,
                ChartLayer::RestrictedAreas,
                ChartLayer::CautionAreas,
            ];
        },
    );
    assert_eq!(kept.features_drawn, 1);
}

/// Depth figures at these longitudes and depths, as the rules of S-101 place them.
fn figures(at: &[(f64, f64)], minimum: &str) -> super::Painted {
    let soundings = at
        .iter()
        .map(|&(longitude, depth)| (point(longitude, 0.5), depth))
        .collect();
    let places: String = at
        .iter()
        .map(|(longitude, _)| {
            format!("AugmentedPoint:GeographicCRS,{longitude},0.5;PointInstruction:FIGURE;")
        })
        .collect();
    let feature = made(
        Class::Soundings,
        "soundings",
        Shape::Soundings(soundings),
        Values::default(),
    );
    picture(
        &[feature, land(0.0)],
        &format!("'{minimum}ViewingGroup:33010;{places}'"),
        |request| request.width = 300,
    )
}

/// SPEC-0278, criteria 3 and 4.
#[test]
fn of_figures_on_one_another_the_shallowest_is_drawn() {
    let apart = figures(&[(0.1, 5.0), (0.9, 3.0)], "");
    assert!(!apart.left_out.contains_key("SoundingOverlap"));
    let together = figures(&[(0.5, 5.0), (0.501, 3.0), (0.502, 4.0)], "");
    assert_eq!(together.left_out["SoundingOverlap"], 2);
    // The shallowest is the one drawn: alone it gives the same picture.
    let alone = figures(&[(0.501, 3.0)], "");
    assert_eq!(together.png, alone.png);
}

/// SPEC-0278, criterion 5.
#[test]
fn a_figure_below_its_scale_minimum_takes_no_place() {
    let sounding = |longitude, depth| {
        made(
            Class::Soundings,
            "soundings",
            Shape::Soundings(vec![(point(longitude, 0.5), depth)]),
            Values::default(),
        )
    };
    let place = |longitude: &str, minimum: &str| {
        format!(
            "'{minimum}ViewingGroup:33010;AugmentedPoint:GeographicCRS,{longitude},0.5;\
             PointInstruction:FIGURE'"
        )
    };
    let body = format!(
        "(id == HostGetFeatureIDs()[1]) and {} or {}",
        place("0.5", "ScaleMinimum:1000;"),
        place("0.501", "")
    );
    let both = picture(&[sounding(0.5, 1.0), sounding(0.501, 3.0)], &body, |_| {});
    assert_eq!(both.features_drawn, 1);
    assert!(!both.left_out.contains_key("SoundingOverlap"));
}
