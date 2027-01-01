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
