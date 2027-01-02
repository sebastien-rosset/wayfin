//! SPEC-0191, criterion 12, and SPEC-0297, criterion 6.

#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn what_the_store_says_is_told_as_it_is() {
    for (store, client) in [
        (ChartError::BadArea, ChartQueryError::BadRequest),
        (ChartError::TooMany, ChartQueryError::TooMany),
        (
            ChartError::Unreadable("why".into()),
            ChartQueryError::Unreadable("why".into()),
        ),
        (
            ChartError::Failed("why".into()),
            ChartQueryError::Failed("why".into()),
        ),
    ] {
        assert_eq!(told(store), client);
    }
}

/// A feature of one point, as the store gives it.
fn at_point(latitude: f64, longitude: f64) -> Found {
    let position = Position::from_degrees(latitude, longitude).unwrap();
    Found {
        cell: "TEST".to_owned(),
        place: 0,
        class: chart::model::Class::Other,
        record: chart::record::Record {
            id: chart::model::FeatureId {
                agency: 1,
                number: 1,
                subdivision: 1,
            },
            source: chart::model::Code::Number(0),
            name: "Landmark".into(),
            values: chart::model::Values::default(),
            attributes: Vec::new(),
            written: Vec::new(),
            links: Vec::new(),
            qualities: Vec::new(),
        },
        pieces: vec![chart::pieces::Piece {
            shape: chart::pieces::Shape::Point(chart::pieces::Point::new(position)),
            quality: chart::model::Quality::default(),
        }],
    }
}

/// SPEC-0297, criterion 6: where the middle of a picture is.
#[test]
fn the_middle_is_of_the_area_asked_for_or_else_of_the_features() {
    let none = || std::iter::empty::<&Found>();
    let of = |position: Option<Position>| {
        let position = position.unwrap();
        (
            (position.latitude_degrees() * 1e6).round() / 1e6,
            (position.longitude_degrees() * 1e6).round() / 1e6,
        )
    };
    let area = |south, west, north, east| {
        of(middle(
            Some(&Area {
                south,
                west,
                north,
                east,
            }),
            none(),
        ))
    };
    assert_eq!(area(10.0, 20.0, 30.0, 50.0), (20.0, 35.0));
    // Across the 180th meridian.
    assert_eq!(area(-10.0, 170.0, 0.0, -150.0), (-5.0, -170.0));
    assert_eq!(area(0.0, 160.0, 2.0, -170.0), (1.0, 175.0));
    // An area of no width is where it is, not half the world away.
    assert_eq!(area(0.0, 20.0, 2.0, 20.0), (1.0, 20.0));
    let features = [at_point(10.0, 20.0), at_point(30.0, 60.0)];
    assert_eq!(of(middle(None, features.iter())), (20.0, 40.0));
}

/// SPEC-0297, criterion 6.
#[test]
fn the_day_of_a_picture_is_the_local_one_where_the_chart_is() {
    let file = ZoneFile::read(crate::local_time::BUILT_IN).unwrap();
    let day = |position, utc: &str| {
        let local = local_millis(&file, position, engine_api::utc_millis(utc).unwrap());
        engine_api::utc_text(local)[..10].to_owned()
    };
    let area = |south, west, north, east| Area {
        south,
        west,
        north,
        east,
    };
    let none = || std::iter::empty();
    // San Francisco is eight hours behind UTC in winter.
    let bay = middle(Some(&area(37.0, -123.0, 38.0, -122.0)), none());
    assert_eq!(day(bay, "2027-01-02T07:59:00Z"), "2027-01-01");
    assert_eq!(day(bay, "2027-01-02T08:00:00Z"), "2027-01-02");
    // Fiji, by an area across the 180th meridian, is ahead.
    let fiji = middle(Some(&area(-19.0, 177.0, -16.0, -178.0)), none());
    assert_eq!(day(fiji, "2027-01-01T13:00:00Z"), "2027-01-02");
    assert_eq!(day(None, "2027-01-01T23:00:00Z"), "2027-01-01");
    assert_eq!(middle(None, none()), None);
}

/// SPEC-0297, criterion 8.
#[test]
fn a_picture_of_another_day_or_of_several_says_so() {
    let time = |text| engine_api::utc_millis(text).unwrap();
    let today = time("2027-06-01T09:00:00Z");
    let later = time("2027-06-01T23:00:00Z");
    assert!(!other_day(later, None, today));
    assert!(!other_day(today, Some(later), today));
    assert!(other_day(time("2027-06-02T09:00:00Z"), None, today));
    assert!(other_day(today, Some(time("2027-06-03T09:00:00Z")), today));
    // An end before the start asks for the one day.
    assert!(!other_day(today, Some(time("2027-05-01T09:00:00Z")), today));
}
