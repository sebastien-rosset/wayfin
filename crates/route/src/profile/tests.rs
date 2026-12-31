//! SPEC-0194, criteria 1 to 5.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use engine_api::{Margins, NightBegins};
use proptest::prelude::*;

use super::*;

fn cruise(settings: &str) -> Result<RoutingProfile, Vec<String>> {
    read(
        "cruise",
        &format!("schema = 1\nname = \"Cruise\"\n{settings}"),
    )
}

fn value(settings: &ProfileSettings, name: &str) -> f64 {
    let at = PARAMETERS.iter().position(|p| p.name == name).unwrap();
    values(settings)[at]
}

// Criterion 1.
// SPEC-0250, criterion 8: one declaration, read by the document, the profile and the check.
#[test]
fn every_setting_is_declared_with_limits_that_hold_its_standard_value() {
    let names: Vec<&str> = PARAMETERS.iter().map(|p| p.name).collect();
    assert_eq!(
        names,
        [
            "under_keel",
            "overhead",
            "land",
            "dangers",
            "lit_marks",
            "unlit_marks",
            "structures",
            "zone_margin",
            "course_mark",
            "lane_angle"
        ]
    );
    for p in PARAMETERS {
        assert!(!p.description.is_empty(), "{}", p.name);
        assert!(
            p.limits.min > 0.0 && p.limits.holds(p.usual()),
            "{}",
            p.name
        );
        assert_eq!(value(&STANDARD, p.name), p.usual());
        // A lane is taken as followed or crossed within less of an angle by the careful.
        let safer = if p.name == "lane_angle" {
            Safer::Smaller
        } else {
            Safer::Larger
        };
        assert_eq!(p.safer, safer, "{}", p.name);
    }
    assert_eq!(standard().id, STANDARD_ID);
    assert_eq!(standard().name, "Standard");
    assert_eq!(standard().settings, STANDARD);
    assert!(standard().less_safe.is_empty());
}

// Criterion 2.
#[test]
fn what_a_document_states_is_used_and_the_rest_is_standard() {
    let found = cruise("under_keel = 1.5\nland = 200").unwrap();
    assert_eq!(
        (found.id.as_str(), found.name.as_str()),
        ("cruise", "Cruise")
    );
    let expected = ProfileSettings {
        under_keel: 1.5,
        land: 200.0,
        ..STANDARD
    };
    assert_eq!(found.settings, expected);
    assert_eq!(cruise("").unwrap().settings, STANDARD);
}

// Criterion 2.
#[test]
fn values_at_the_limits_are_taken() {
    for p in PARAMETERS {
        for limit in [p.limits.min, p.limits.max] {
            let found = cruise(&format!("{} = {limit}", p.name)).unwrap();
            assert_eq!(value(&found.settings, p.name), limit, "{}", p.name);
        }
    }
}

// Criterion 3.
// SPEC-0205, criterion 5: a lane angle above 45° is one such value.
#[test]
fn a_value_outside_its_limits_is_refused_by_name() {
    for p in PARAMETERS {
        for wrong in [p.limits.min - 0.001, p.limits.max + 0.001, 0.0, -1.0] {
            let problems = cruise(&format!("{} = {wrong}", p.name)).unwrap_err();
            assert!(problems[0].starts_with(p.name), "{problems:?}");
        }
        for wrong in ["nan", "inf", "\"10\"", "true"] {
            let problems = cruise(&format!("{} = {wrong}", p.name)).unwrap_err();
            assert!(problems[0].starts_with(p.name), "{problems:?}");
        }
    }
}

// Criterion 3.
#[test]
fn every_fault_of_a_document_is_named() {
    let problems = read("x", "schema = 2\nlnd = 3\nland = 0").unwrap_err();
    for start in ["schema", "name", "lnd", "land"] {
        assert!(
            problems.iter().any(|p| p.starts_with(start)),
            "{problems:?}"
        );
    }
    assert!(read("x", "not toml [").unwrap_err()[0].starts_with("not TOML"));
    for name in [String::new(), "n".repeat(65)] {
        assert!(read("x", &format!("schema = 1\nname = \"{name}\"")).is_err());
    }
}

// Criterion 3.
#[test]
fn an_id_is_letters_digits_hyphens_and_underscores() {
    for good in ["a", "In-shore_2", &"a".repeat(64)] {
        assert!(is_id(good), "{good}");
    }
    for bad in ["", "a b", "a.b", "../x", "a/b", "é", &"a".repeat(65)] {
        assert!(!is_id(bad), "{bad}");
        assert!(read(bad, "schema = 1\nname = \"n\"").is_err(), "{bad}");
    }
    let problems = read(STANDARD_ID, "schema = 1\nname = \"Mine\"").unwrap_err();
    assert!(problems[0].contains("shipped"), "{problems:?}");
}

// Criterion 4.
#[test]
fn settings_below_those_of_standard_are_named() {
    let found = cruise("under_keel = 0.4\nland = 49.9\ndangers = 50\nstructures = 100").unwrap();
    assert_eq!(found.less_safe, ["under_keel", "land"]);
}

// Criterion 4.
#[test]
fn which_way_is_less_safe_follows_the_direction() {
    assert!(less(Safer::Larger, 1.0, 2.0));
    assert!(!less(Safer::Larger, 2.0, 2.0));
    assert!(!less(Safer::Larger, 3.0, 2.0));
    assert!(less(Safer::Smaller, 3.0, 2.0));
    assert!(!less(Safer::Smaller, 2.0, 2.0));
    assert!(!less(Safer::Smaller, 1.0, 2.0));
}

// Criterion 5.
#[test]
fn the_limits_of_a_check_are_the_boat_and_the_profile() {
    let boat = BoatDimensions {
        draft: 2.1,
        air_draft: 19.0,
        beam: 4.2,
    };
    let settings = ProfileSettings {
        under_keel: 1.0,
        overhead: 2.0,
        land: 3.0,
        dangers: 4.0,
        lit_marks: 5.0,
        unlit_marks: 6.0,
        structures: 7.0,
        zone_margin: 80.0,
        course_mark: 9.0,
        lane_angle: 0.2,
        cable_margin: None,
        channel_preference: 1.0,
        turbulence_detour: 2.5,
        traffic_rules: false,
        avoid_ship_channels: true,
        avoid_schemes: true,
        scheme_distance: 350.0,
    };
    let expected = CheckLimits {
        draft: 2.1,
        under_keel: 1.0,
        air_draft: 19.0,
        overhead: 2.0,
        beam: 4.2,
        land: 3.0,
        dangers: 4.0,
        lit_marks: 5.0,
        unlit_marks: 6.0,
        structures: 7.0,
        zone_margin: 80.0,
        lane_angle: 0.2,
        cable_margin: None,
        traffic_rules: false,
        avoid_ship_channels: true,
        scheme_distance: Some(350.0),
        turbulence_detour: 2.5,
    };
    assert_eq!(limits(&boat, &settings), expected);
    // With no scheme avoided there is no distance to keep.
    let near = ProfileSettings {
        avoid_schemes: false,
        ..settings
    };
    assert_eq!(limits(&boat, &near).scheme_distance, None);
}

proptest! {
    // SPEC-0197, criterion 2 (ADR-0017): at night no setting is less safe than by day, nor than
    // what the night table says.
    #[test]
    fn a_night_setting_is_at_least_as_safe_as_the_day_and_the_table(
        day in proptest::collection::vec(0.0_f64..=1.0, PARAMETERS.len()),
        night in proptest::collection::vec(proptest::option::of(0.0_f64..=1.0), PARAMETERS.len()),
    ) {
        let within = |p: &Parameter, part: f64| p.limits.min + part * (p.limits.max - p.limits.min);
        let mut text = String::new();
        for (p, part) in PARAMETERS.iter().zip(&day) {
            text.push_str(&format!("{} = {:?}\n", p.name, within(p, *part)));
        }
        text.push_str("[night]\n");
        for (p, part) in PARAMETERS.iter().zip(&night) {
            if let Some(part) = part {
                text.push_str(&format!("{} = {:?}\n", p.name, within(p, *part)));
            }
        }
        let found = cruise(&text).unwrap();
        for (p, part) in PARAMETERS.iter().zip(&night) {
            let at_night = value(&found.night, p.name);
            prop_assert!(!less(p.safer, at_night, value(&found.settings, p.name)));
            if let Some(part) = part {
                prop_assert!(!less(p.safer, at_night, within(p, *part)));
            }
        }
    }

    // Criterion 3.
    #[test]
    fn no_text_makes_the_reader_panic(id in ".{0,70}", text in ".{0,300}") {
        let _ = read(&id, &text);
    }
}

// SPEC-0197, criterion 2.
#[test]
fn a_setting_at_night_is_the_safer_of_day_and_night() {
    let found = cruise("unlit_marks = 40\nland = 80\n[night]\nland = 60\ndangers = 90").unwrap();
    assert_eq!(found.settings.unlit_marks, 40.0);
    let night = ProfileSettings {
        // Standard's night value, since the table states none.
        unlit_marks: 50.0,
        // By day it is more, and a night table never makes it less.
        land: 80.0,
        dangers: 90.0,
        ..found.settings
    };
    assert_eq!(found.night, night);
    assert_eq!(standard().night.unlit_marks, 50.0);
    assert_eq!(standard().night.land, STANDARD.land);
    assert!(standard().less_safe.is_empty());
}

// SPEC-0197, criterion 2.
#[test]
fn settings_less_safe_at_night_are_named() {
    let found = cruise("[night]\nunlit_marks = 40").unwrap();
    assert_eq!(found.less_safe, ["night.unlit_marks"]);
    let found = cruise("unlit_marks = 20\n[night]\nunlit_marks = 40").unwrap();
    assert_eq!(found.less_safe, ["unlit_marks", "night.unlit_marks"]);
    let found = cruise("unlit_marks = 200").unwrap();
    assert!(found.less_safe.is_empty());
}

// SPEC-0197, criterion 2.
#[test]
fn a_fault_in_the_night_table_is_named() {
    for (table, start) in [
        ("[night]\nland = 0", "night.land"),
        ("[night]\nlnd = 5", "night.lnd"),
        ("night = 5", "night"),
        ("[[night]]\nland = 5", "night"),
    ] {
        let problems = cruise(table).unwrap_err();
        assert!(problems[0].starts_with(start), "{table}: {problems:?}");
    }
}

// SPEC-0194, criterion 10.
#[test]
fn the_zone_margin_and_lane_angle_are_those_of_adr_0020_unless_stated() {
    assert_eq!(STANDARD.zone_margin, 500.0);
    assert!((STANDARD.lane_angle.to_degrees() - 30.0).abs() < 1e-9);
    let found = cruise("zone_margin = 60\nlane_angle = 0.6").unwrap();
    assert_eq!(found.less_safe, ["zone_margin", "lane_angle"]);
    let careful = cruise("lane_angle = 0.2\n[night]\nlane_angle = 0.6").unwrap();
    assert_eq!(careful.night.lane_angle, 0.2);
}

// SPEC-0194, criterion 11: the margin under a cable is off unless a document states it, and is
// then less safe than Standard.
#[test]
fn the_cable_margin_is_off_unless_stated() {
    assert_eq!(STANDARD.cable_margin, None);
    let off = read("x", "schema = 1\nname = \"X\"").unwrap();
    assert_eq!(
        (off.settings.cable_margin, off.night.cable_margin),
        (None, None)
    );

    let on = read("x", "schema = 1\nname = \"X\"\ncable_margin = 3.0").unwrap();
    assert_eq!(
        (on.settings.cable_margin, on.night.cable_margin),
        (Some(3.0), Some(3.0))
    );
    assert_eq!(on.less_safe, ["cable_margin"]);
    let boat = BoatDimensions {
        draft: 2.0,
        air_draft: 18.0,
        beam: 4.0,
    };
    assert_eq!(limits(&boat, &on.settings).cable_margin, Some(3.0));

    for wrong in [
        "cable_margin = 0.0",
        "cable_margin = 51.0",
        "[night]\ncable_margin = 3.0",
    ] {
        assert!(
            read("x", &format!("schema = 1\nname = \"X\"\n{wrong}")).is_err(),
            "{wrong}"
        );
    }
}

fn margins(values: [f64; 7]) -> Margins {
    let [
        under_keel,
        land,
        dangers,
        lit_marks,
        unlit_marks,
        structures,
        zone_margin,
    ] = values;
    Margins {
        under_keel,
        land,
        dangers,
        lit_marks,
        unlit_marks,
        structures,
        zone_margin,
    }
}

// SPEC-0203, criterion 1: the sets of Standard.
#[test]
fn standard_has_the_three_sets_of_the_spec() {
    let found = standard();
    let minimum = margins([0.3, 25.0, 25.0, 10.0, 15.0, 10.0, 50.0]);
    assert_eq!(found.minimum, minimum);
    let close = margins([0.2, 0.5, 0.5, 0.5, 0.5, 0.5, 0.0]);
    assert_eq!(found.close_quarters.margins, close);
    assert_eq!(found.close_quarters.length, 2_000.0);
}

// SPEC-0203, criterion 1: each table gives what it states and Standard's where it does not, and a
// minimum not stated is never above the wanted value.
#[test]
fn a_set_is_what_its_table_states() {
    let found = cruise(
        "land = 10\nunlit_marks = 200\n[minimum]\ndangers = 40\n\
         [close_quarters]\nland = 2\nlength = 300",
    )
    .unwrap();
    let minimum = margins([0.3, 10.0, 40.0, 10.0, 15.0, 10.0, 50.0]);
    assert_eq!(found.minimum, minimum);
    let close = margins([0.2, 2.0, 0.5, 0.5, 0.5, 0.5, 0.0]);
    assert_eq!(found.close_quarters.margins, close);
    assert_eq!(found.close_quarters.length, 300.0);
}

// SPEC-0203, criterion 1: what is refused.
#[test]
fn a_set_outside_its_limits_is_refused() {
    for (text, start) in [
        ("[minimum]\nland = 60", "minimum.land"),
        ("land = 30\n[minimum]\nland = 40", "minimum.land"),
        ("[minimum]\nland = 0.5", "minimum.land"),
        ("[minimum]\nlnd = 5", "minimum.lnd"),
        ("[minimum]\noverhead = 1", "minimum.overhead"),
        ("[minimum]\nlength = 100", "minimum.length"),
        ("[close_quarters]\nland = -1", "close_quarters.land"),
        (
            "[close_quarters]\nunder_keel = 0",
            "close_quarters.under_keel",
        ),
        ("[close_quarters]\nlength = 40", "close_quarters.length"),
        ("[close_quarters]\nlength = 6000", "close_quarters.length"),
        ("land = 3705", "land"),
    ] {
        let problems = cruise(text).unwrap_err();
        assert!(problems[0].starts_with(start), "{text}: {problems:?}");
    }
    assert!(cruise("land = 3704\n[close_quarters]\nland = 0").is_ok());
}

// SPEC-0203, criterion 1: a value less safe than Standard's is named with its set.
#[test]
fn a_less_safe_value_is_named_with_its_set() {
    let found = cruise(
        "[minimum]\nland = 20\ndangers = 30\n\
         [close_quarters]\nunder_keel = 0.1\nland = 0\nlength = 3000",
    )
    .unwrap();
    assert_eq!(
        found.less_safe,
        [
            "minimum.land",
            "close_quarters.under_keel",
            "close_quarters.land",
            "close_quarters.length",
        ]
    );
    // A minimum that follows a lower wanted value down is named too.
    let found = cruise("land = 10").unwrap();
    assert_eq!(found.less_safe, ["land", "minimum.land"]);
}

/// SPEC-0204, criterion 8.
#[test]
fn the_preference_for_channels_is_a_quarter_unless_stated() {
    assert!((STANDARD.channel_preference - 1.0).abs() < 1e-12);
    let stated = |text| cruise(text).map(|profile| profile.settings.channel_preference);
    assert_eq!(stated("channel_preference = 0.0"), Ok(0.0));
    assert_eq!(stated("channel_preference = 1.0"), Ok(1.0));
    assert_eq!(stated(""), Ok(1.0));
    assert!(stated("channel_preference = -0.1").is_err());
    assert!(stated("channel_preference = 1.1").is_err());
    // A preference is no margin: neither value is less safe than Standard.
    assert!(
        cruise("channel_preference = 0.0")
            .unwrap()
            .less_safe
            .is_empty()
    );
}

// SPEC-0206, criterion 7: the profile says how long a solve may take.
#[test]
fn the_solve_time_limit_is_600_seconds_unless_the_profile_says_less() {
    assert!((standard().solve_time_limit - 600.0).abs() < f64::EPSILON);
    let mine = cruise("solve_time_limit = 30").unwrap();
    assert!((mine.solve_time_limit - 30.0).abs() < f64::EPSILON);
    assert!(mine.less_safe.is_empty());
    for wrong in ["0.9", "601", "0", "-5", "nan"] {
        let problems = cruise(&format!("solve_time_limit = {wrong}")).unwrap_err();
        assert!(problems[0].starts_with("solve_time_limit"), "{problems:?}");
    }
}

// SPEC-0205, criteria 16 and 18: the profile says whether the traffic rules are heeded; they are
// unless it says not, and a profile that says not is less safe.
#[test]
fn the_traffic_rules_are_on_unless_the_profile_switches_them_off() {
    assert!(standard().settings.traffic_rules);
    assert!(standard().night.traffic_rules);
    assert!(cruise("").unwrap().settings.traffic_rules);
    let off = cruise("traffic_rules = false").unwrap();
    assert!(!off.settings.traffic_rules && !off.night.traffic_rules);
    assert_eq!(off.less_safe, ["traffic_rules"]);
    let boat = BoatDimensions {
        draft: 2.0,
        air_draft: 15.0,
        beam: 4.0,
    };
    assert!(!limits(&boat, &off.settings).traffic_rules);
    let problems = cruise("traffic_rules = 1").unwrap_err();
    assert!(problems[0].starts_with("traffic_rules"), "{problems:?}");
}

// SPEC-0197, criterion 8.
#[test]
fn a_profile_says_which_twilight_begins_its_night() {
    assert_eq!(standard().night_begins, NightBegins::Sunset);
    assert_eq!(cruise("").unwrap().night_begins, NightBegins::Sunset);
    for (word, begins, less) in [
        ("sunset", NightBegins::Sunset, false),
        ("civil", NightBegins::CivilTwilight, true),
        ("nautical", NightBegins::NauticalTwilight, true),
        ("astronomical", NightBegins::AstronomicalTwilight, true),
    ] {
        let mine = cruise(&format!("night_begins = \"{word}\"")).unwrap();
        assert_eq!(mine.night_begins, begins);
        assert_eq!(mine.less_safe.iter().any(|n| n == "night_begins"), less);
    }
    for wrong in [
        "night_begins = \"dusk\"",
        "[night]\nnight_begins = \"civil\"",
    ] {
        let problems = cruise(wrong).unwrap_err();
        assert!(problems[0].contains("night_begins"), "{problems:?}");
    }
}

// SPEC-0205, criteria 4 and 9: Standard avoids neither; a document that says so does, by day and
// at night, and no such choice is less safe.
#[test]
fn a_profile_states_what_it_keeps_clear_of() {
    let standard = standard().settings;
    assert!(!standard.avoid_ship_channels && !standard.avoid_schemes);
    assert_eq!(standard.scheme_distance, 200.0);
    let text = "schema = 1\nname = \"Clear\"\navoid_ship_channels = true\navoid_schemes = true\n\
                scheme_distance = 500\n";
    let read = read("clear", text).unwrap();
    for settings in [read.settings, read.night] {
        assert!(settings.avoid_ship_channels && settings.avoid_schemes);
        assert_eq!(settings.scheme_distance, 500.0);
    }
    assert_eq!(read.less_safe, Vec::<String>::new());
}

// SPEC-0230, criterion 9: Standard keeps clear of water turbulence, a document that states
// nothing does too, and one that states 0 is listed as less safe.
#[test]
fn turbulence_is_heeded_unless_a_profile_says_not() {
    assert!((standard().settings.turbulence_detour - 1.0).abs() < 1e-9);
    let silent = cruise("").unwrap();
    assert!((silent.night.turbulence_detour - 1.0).abs() < 1e-9);
    let off = cruise("turbulence_detour = 0.0").unwrap();
    assert!(off.settings.turbulence_detour.abs() < 1e-9);
    assert!(off.night.turbulence_detour.abs() < 1e-9);
    assert_eq!(off.less_safe, ["turbulence_detour"]);
}
