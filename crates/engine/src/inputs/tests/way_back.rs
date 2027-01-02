//! SPEC-0114, criterion 12: the way back to the place of an alert.

use engine_api::View;

use super::*;

fn at(latitude: &str, millis: u64, p: &mut Pipeline) {
    // The fix's own time moves on with the arrival, or it is a repeat of an old fix.
    let seconds = millis / 1000;
    let time = format!("12{:02}{:02}", 35 + seconds / 60, seconds % 60);
    let body = format!("GPGLL,{latitude},N,01131.000,E,{time},A");
    // The store takes nothing from far ahead of where it was last told the time is.
    p.tick(ms(millis.saturating_sub(100)));
    line(p, 0, millis, sentence(&body));
    p.tick(ms(millis));
}

fn view(p: &Pipeline, millis: u64) -> View {
    View::new(p.cell().load(), ms(millis)).with_alerts(p.alerts().load())
}

#[test]
fn the_way_back_is_from_where_the_boat_is_to_where_the_button_was_pressed() {
    let mut p = pipeline(&["gps"]);
    at("4807.000", 1000, &mut p);
    p.raise_mob("crew", ms(1000)).expect("raised");
    let id = p.alerts().load()[0].id;
    // A mile north of the place, late enough to have sailed there: it is due south.
    at("4808.000", 41_000, &mut p);
    let way = view(&p, 41_000).way_to(id).expect("a way back");
    assert!((way.distance - 1853.0).abs() < 3.0, "{way:?}");
    assert!((way.bearing.radians() - std::f64::consts::PI).abs() < 1e-6);
    assert_eq!(way.magnetic_bearing, None);
    assert!((way.to.latitude_degrees() - (48.0 + 7.0 / 60.0)).abs() < 1e-9);
    // A position that is no longer fresh leads nowhere.
    assert_eq!(view(&p, 100_000).way_to(id), None);
}

#[test]
fn there_is_no_way_to_an_alert_without_a_place_or_to_none() {
    let mut p = pipeline(&["gps"]);
    p.raise_mob("crew", ms(1000)).expect("raised");
    let id = p.alerts().load()[0].id;
    at("4808.000", 2000, &mut p);
    assert_eq!(view(&p, 2000).way_to(id), None);
    p.end_alert(id, "crew", ms(2000)).expect("ended");
    p.acknowledge(id, "crew", ms(2000)).expect("acknowledged");
    assert_eq!(view(&p, 2000).way_to(id), None);
}
