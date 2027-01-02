//! SPEC-0194, criteria 7 to 9: routing profiles of a data directory through `engine-api`.
//! SPEC-0197, criterion 7.

use engine_api::{
    BoatDimensions, ChartQueryError, ChartRead, CheckPoint, CheckedRoute, FindingKind, LegMethod,
    ProfileEntry, ProfileRead, ProfileSettings, RouteTiming, When, utc_millis,
};
use route::profile::STANDARD;

use super::{Dir, at, cell, with_unlit_buoys};

const BOAT: BoatDimensions = BoatDimensions {
    draft: 2.0,
    air_draft: 15.0,
    beam: 4.0,
};

fn open(dir: &Dir) -> impl ChartRead + ProfileRead {
    engine::charts(&dir.0).unwrap()
}

/// A leg over the rocks of the cell of [`with_rocks`], or `north` of a degree from them.
fn check(dir: &Dir, north: f64, profile: Option<&str>) -> Result<CheckedRoute, ChartQueryError> {
    let point = |longitude| CheckPoint {
        position: at(longitude, 50.5 + north),
        method: LegMethod::Rhumb,
        set: None,
    };
    open(dir).check_route(
        &[point(10.001), point(10.02)],
        Some(&BOAT),
        profile,
        &RouteTiming::Any,
    )
}

/// A cell of 20 m water with rocks of 1 m along its middle parallel.
fn with_rocks() -> Dir {
    let dir = Dir::new();
    dir.add(&cell("C1", 10.0, 50.0, 20.0, 100, None));
    dir
}

fn named(name: &str, rest: &str) -> String {
    format!("schema = 1\nname = \"{name}\"\n{rest}")
}

fn list(dir: &Dir) -> Vec<ProfileEntry> {
    open(dir).routing_profiles().unwrap()
}

fn problems(entry: &ProfileEntry) -> &[String] {
    entry.profile.as_ref().unwrap_err()
}

// Criterion 7.
#[test]
fn standard_is_listed_first_and_then_every_document() {
    let dir = Dir::new();
    let alone = list(&dir);
    assert_eq!(alone.len(), 1);
    assert_eq!(alone[0].id, "standard");
    assert_eq!(alone[0].profile.as_ref().unwrap().settings, STANDARD);

    dir.profile("race", &named("Inshore", "land = 5\n"));
    dir.profile("cruise", &named("Cruise", "land = 200\n"));
    dir.profile("broken", &named("Broken", "land = 0\nlnd = 3\n"));
    dir.profile("standard", &named("Mine", ""));
    dir.profile("my boat", &named("Spaced", ""));
    let all = list(&dir);
    let ids: Vec<&str> = all.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "standard", "broken", "cruise", "my boat", "race", "standard"
        ]
    );
    assert_eq!(problems(&all[1]).len(), 2);
    assert_eq!(all[2].profile.as_ref().unwrap().settings.land, 200.0);
    assert!(problems(&all[3])[0].contains("id"));
    assert_eq!(
        all[4].profile.as_ref().unwrap().less_safe,
        ["land", "minimum.land"]
    );
    assert!(problems(&all[5])[0].contains("shipped"));
}

// Criterion 7.
#[test]
fn documents_beyond_the_most_are_said_and_not_read() {
    let dir = Dir::new();
    for n in 100..166 {
        dir.profile(&format!("p{n}"), &named("P", ""));
    }
    let all = list(&dir);
    assert_eq!(all.len(), 67);
    assert!(all[64].profile.is_ok());
    for over in &all[65..] {
        assert!(problems(over)[0].contains("64"), "{over:?}");
    }
}

// Criterion 7.
#[test]
fn a_folder_that_cannot_be_read_is_an_error() {
    let dir = Dir::new();
    std::fs::write(dir.0.join("routing-profiles"), "a file").unwrap();
    assert!(open(&dir).routing_profiles().is_err());
}

// Criterion 8.
#[test]
fn a_check_uses_the_profile_asked_for_as_it_is_now() {
    let dir = with_rocks();
    let found = check(&dir, 0.0, None).unwrap();
    assert_eq!(found.profile.id, "standard");
    assert_eq!(found.profile.settings, STANDARD);
    assert!(!found.check.clear);

    // About 111 m north of the rocks: clear at 50 m from dangers, not at 200.
    assert!(check(&dir, 0.001, None).unwrap().check.clear);
    dir.profile("wide", &named("Wide", "dangers = 200\n"));
    let wide = check(&dir, 0.001, Some("wide")).unwrap();
    assert!(!wide.check.clear);
    assert_eq!(
        wide.check.findings[0].kind,
        FindingKind::Shallow { depth: 1.0 }
    );
    let settings = ProfileSettings {
        dangers: 200.0,
        ..STANDARD
    };
    assert_eq!(
        (wide.profile.id.as_str(), wide.profile.name.as_str()),
        ("wide", "Wide")
    );
    assert_eq!(wide.profile.settings, settings);

    dir.profile("wide", &named("Wide", "dangers = 20\n"));
    let narrow = check(&dir, 0.001, Some("wide")).unwrap();
    assert!(narrow.check.clear, "{:?}", narrow.check.findings);
    assert_eq!(narrow.profile.less_safe, ["dangers", "minimum.dangers"]);
    assert!(check(&dir, 0.001, Some("standard")).unwrap().check.clear);
}

// Criterion 8.
#[test]
fn a_profile_changed_while_the_charts_are_open_counts_at_the_next_check() {
    let dir = with_rocks();
    let charts = open(&dir);
    let point = |longitude| CheckPoint {
        position: at(longitude, 50.501),
        method: LegMethod::Rhumb,
        set: None,
    };
    let clear = |id| {
        charts
            .check_route(
                &[point(10.001), point(10.02)],
                Some(&BOAT),
                Some(id),
                &RouteTiming::Any,
            )
            .map(|found| found.check.clear)
    };
    dir.profile("mine", &named("Mine", "dangers = 200\n"));
    assert_eq!(clear("mine"), Ok(false));
    dir.profile("mine", &named("Mine", "dangers = 20\n"));
    assert_eq!(clear("mine"), Ok(true));
}

// Criterion 9.
#[test]
fn a_profile_that_cannot_be_used_refuses_the_check() {
    let dir = with_rocks();
    dir.profile("broken", &named("Broken", "land = 0\n"));
    std::fs::write(dir.0.join("outside.toml"), named("Outside", "")).unwrap();
    for (id, why) in [
        ("missing", "no profile"),
        ("broken", "land"),
        ("../outside", "id"),
        ("", "id"),
    ] {
        let Err(ChartQueryError::Profile(said)) = check(&dir, 0.001, Some(id)) else {
            panic!("{id} was not refused");
        };
        assert!(said.contains(why), "{id}: {said}");
    }
}

// SPEC-0197, criterion 7. The buoy is about 62 m north of the leg. With half the beam and the 20 m
// of its zone of confidence, the day keeps 52 m and the night 72 m.
#[test]
fn an_unlit_mark_is_kept_farther_off_at_night() {
    let dir = Dir::new();
    dir.add(&with_unlit_buoys(&[(10.01, 50.20056)]));
    let point = |longitude| CheckPoint {
        position: at(longitude, 50.2),
        method: LegMethod::Rhumb,
        set: None,
    };
    let check = |timing: RouteTiming<When>| {
        open(&dir)
            .check_route(&[point(10.001), point(10.02)], Some(&BOAT), None, &timing)
            .unwrap()
    };
    let departing = |time: &str| RouteTiming::Departing {
        at: When::Utc(utc_millis(time).unwrap()),
        speed: 3.0,
    };
    let day = check(departing("2026-06-21T11:00:00Z"));
    assert!(day.check.clear, "{:?}", day.check.findings);
    assert!(!day.legs[0].night && day.legs[0].arrives.is_some());
    for found in [
        check(departing("2026-06-21T23:00:00Z")),
        check(RouteTiming::Any),
    ] {
        assert!(found.legs[0].night);
        assert_eq!(found.check.findings[0].kind, FindingKind::Mark);
        assert!(!found.check.clear);
    }
    assert_eq!(day.profile.night.unlit_marks, 50.0);
}

// SPEC-0197, criterion 7: each leg keeps its own margins. An unlit buoy stands 62 m beside the
// middle of each of two legs; the sun sets at 20:2x UTC at 10° E, 50° N on 2026-06-21 and rises
// near 03:2x.
#[test]
fn only_the_marks_beside_night_legs_are_kept_farther_off() {
    let dir = Dir::new();
    dir.add(&with_unlit_buoys(&[(10.05, 50.20056), (10.15, 50.20056)]));
    let points: Vec<CheckPoint> = [10.001, 10.1, 10.2]
        .iter()
        .map(|longitude| CheckPoint {
            position: at(*longitude, 50.2),
            method: LegMethod::Rhumb,
            set: None,
        })
        .collect();
    // Each leg is about 7 km: an hour at 2 m/s.
    for (departure, night) in [
        ("2026-06-21T18:30:00Z", [false, true]),
        ("2026-06-22T02:30:00Z", [true, false]),
    ] {
        let timing = RouteTiming::Departing {
            at: When::Utc(utc_millis(departure).unwrap()),
            speed: 2.0,
        };
        let found = open(&dir)
            .check_route(&points, Some(&BOAT), None, &timing)
            .unwrap();
        assert_eq!([found.legs[0].night, found.legs[1].night], night);
        let legs: Vec<usize> = found.check.findings.iter().map(|f| f.leg).collect();
        assert_eq!(legs, [usize::from(night[1])], "{departure}");
    }
}

// SPEC-0194, criterion 12.
#[test]
fn a_check_that_gives_no_boat_takes_the_one_of_the_settings() {
    let dir = with_rocks();
    let points = [at(10.001, 50.5), at(10.02, 50.5)].map(|position| CheckPoint {
        position,
        method: LegMethod::Rhumb,
        set: None,
    });
    let check = |boat: Option<&BoatDimensions>| {
        open(&dir).check_route(&points, boat, None, &RouteTiming::Any)
    };
    let save = |text: &str| std::fs::write(dir.0.join("design.toml"), text).unwrap();
    let whole = "draft = 2.0\nair_height = 15.0\nbeam = 4.0\n";

    save(whole);
    assert_eq!(check(None).unwrap(), check(Some(&BOAT)).unwrap());

    for (missing, key) in [
        ("draft = 2.0\n", "design.draft"),
        ("air_height = 15.0\n", "design.air_height"),
        ("beam = 4.0\n", "design.beam"),
    ] {
        save(&whole.replace(missing, ""));
        assert_eq!(check(None), Err(ChartQueryError::NoDimension(key)));
        // A boat that is given needs no settings.
        assert!(check(Some(&BOAT)).is_ok());
    }
    // A value outside what a boat can be is not taken.
    save(&whole.replace("draft = 2.0", "draft = 300.0"));
    assert_eq!(
        check(None),
        Err(ChartQueryError::NoDimension("design.draft"))
    );
}
