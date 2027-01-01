//! SPEC-0310, criteria 1 to 6, 8 and 9.

#![allow(clippy::unwrap_used)]

use super::{DAY, HOUR, Timeline, Zoom, clock, date, distance};

/// Friday 2027-01-01T14:32:00Z.
const NOW: i64 = 1_798_813_920_000;
const MINUTE: i64 = 60_000;
const WIDTH: f64 = 900.0;
const NOW_: Option<i64> = Some(NOW);

fn utc(_: i64) -> i32 {
    0
}

fn at(zoom: Zoom) -> Timeline {
    let mut slider = Timeline::new();
    for _ in 0..5 {
        slider.zoom_in();
    }
    for _ in 0..5 {
        if slider.zoom() != zoom {
            slider.zoom_out();
        }
    }
    slider
}

/// Criterion 1.
#[test]
fn the_view_follows_now_until_a_time_is_chosen() {
    let mut slider = Timeline::new();
    assert!(slider.is_live());
    assert_eq!(slider.view(NOW + HOUR), NOW + HOUR);
    slider.step(true, NOW_);
    assert!(!slider.is_live());
    assert_eq!(slider.view(NOW + 10 * MINUTE), NOW + HOUR);
    slider.go_live();
    assert_eq!(slider.view(NOW + 10 * MINUTE), NOW + 10 * MINUTE);
}

/// Criterion 2.
#[test]
fn a_drag_moves_the_time_with_the_ruler() {
    let mut slider = Timeline::new();
    slider.press(NOW_);
    // A ninth of a day's ruler, to the left: 2 h 40 min later.
    slider.drag(-100.0, WIDTH, NOW_);
    assert_eq!(slider.view(NOW), NOW + 160 * MINUTE);
    // The distance is from where the drag started, not from the last step.
    slider.drag(100.0, WIDTH, NOW_);
    assert_eq!(slider.view(NOW), NOW - 160 * MINUTE);
}

/// Criteria 2 and 4.
#[test]
fn a_tap_chooses_the_time_under_it_and_puts_it_a_third_from_the_left() {
    let mut slider = Timeline::new();
    slider.tap(600.0, WIDTH, NOW_);
    assert_eq!(slider.view(NOW), NOW + 8 * HOUR);
    slider.tap(300.0, WIDTH, NOW_);
    assert_eq!(slider.view(NOW), NOW + 8 * HOUR);
    slider.tap(0.0, WIDTH, NOW_);
    assert_eq!(slider.view(NOW), NOW);
}

/// Criterion 2.
#[test]
fn a_step_is_that_of_the_zoom() {
    for (zoom, step) in [
        (Zoom::Hours6, 15 * MINUTE),
        (Zoom::Day, HOUR),
        (Zoom::Days3, 3 * HOUR),
        (Zoom::Days10, 12 * HOUR),
        (Zoom::Year, 7 * DAY),
    ] {
        let mut slider = at(zoom);
        slider.step(true, NOW_);
        assert_eq!(slider.view(NOW), NOW + step, "{zoom:?}");
        slider.step(false, NOW_);
        slider.step(false, NOW_);
        assert_eq!(slider.view(NOW), NOW - step, "{zoom:?}");
    }
}

/// Criterion 3.
#[test]
fn a_time_close_to_now_is_now() {
    let mut slider = Timeline::new();
    // 1/150 of a day is 9 min 36 s, 6 pixels of 900.
    slider.tap(306.0, WIDTH, NOW_);
    assert!(slider.is_live());
    slider.tap(307.0, WIDTH, NOW_);
    assert!(!slider.is_live());
}

/// Criterion 3.
#[test]
fn no_time_is_more_than_366_days_from_now() {
    let mut slider = at(Zoom::Year);
    for _ in 0..80 {
        slider.step(true, NOW_);
    }
    assert_eq!(slider.view(NOW), NOW + 366 * DAY);
    for _ in 0..200 {
        slider.step(false, NOW_);
    }
    assert_eq!(slider.view(NOW), NOW - 366 * DAY);
    slider.press(NOW_);
    slider.drag(-1e12, WIDTH, NOW_);
    assert_eq!(slider.view(NOW), NOW + 366 * DAY);
}

/// Criterion 3: input that is not a number changes nothing.
#[test]
fn a_ruler_with_no_width_or_a_wild_number_changes_nothing() {
    let mut slider = Timeline::new();
    slider.tap(600.0, 0.0, NOW_);
    slider.tap(f64::NAN, WIDTH, NOW_);
    slider.press(NOW_);
    slider.drag(f64::INFINITY, WIDTH, NOW_);
    slider.pinch_start();
    slider.pinch(f64::NAN);
    assert!(slider.is_live());
    assert_eq!(slider.zoom(), Zoom::Day);
}

/// Criterion 5.
#[test]
fn the_zoom_has_five_spans_and_keeps_the_time() {
    let mut slider = Timeline::new();
    assert_eq!(slider.zoom(), Zoom::Day);
    slider.step(true, NOW_);
    let chosen = slider.view(NOW);
    for zoom in [Zoom::Days3, Zoom::Days10, Zoom::Year, Zoom::Year] {
        slider.zoom_out();
        assert_eq!(slider.zoom(), zoom);
        assert_eq!(slider.view(NOW), chosen);
    }
    assert_eq!(at(Zoom::Hours6).zoom(), Zoom::Hours6);
}

/// Criterion 5.
#[test]
fn a_pinch_changes_the_span_for_each_half_again_of_the_fingers() {
    let mut slider = Timeline::new();
    slider.pinch_start();
    slider.pinch(1.4);
    assert_eq!(slider.zoom(), Zoom::Day);
    slider.pinch(1.6);
    assert_eq!(slider.zoom(), Zoom::Hours6);
    // Back to where the fingers began.
    slider.pinch(1.0);
    assert_eq!(slider.zoom(), Zoom::Day);
    slider.pinch_start();
    slider.pinch(0.3);
    assert_eq!(slider.zoom(), Zoom::Days10);
}

/// Criterion 6.
#[test]
fn the_marks_are_at_round_times_of_the_zone() {
    // India, 5 h 30 min ahead: 20:02 there.
    let ticks = Timeline::new().ruler(WIDTH, NOW, &|_| 19_800);
    let labels: Vec<&str> = ticks.iter().map(|tick| tick.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "15:00",
            "18:00",
            "21:00",
            "Sat 2 Jan",
            "03:00",
            "06:00",
            "09:00",
            "12:00"
        ]
    );
    assert!(
        ticks
            .iter()
            .all(|tick| tick.major == (tick.label == "Sat 2 Jan"))
    );
    // 21:00 there is 15:30 UTC, 58 minutes after the view time, which lies a third along.
    let nine = ticks.iter().find(|tick| tick.label == "21:00").unwrap();
    assert!((nine.x - (300.0 + 58.0 / 1440.0 * WIDTH)).abs() < 1e-6);
}

/// Criterion 6.
#[test]
fn the_marks_stay_round_across_daylight_saving() {
    // Europe goes forward at 2027-03-28T01:00Z: 02:00 becomes 03:00.
    let change = 1_806_195_600_000;
    let offset = move |t: i64| if t < change { 3600 } else { 7200 };
    let ticks = at(Zoom::Hours6).ruler(WIDTH, change, &offset);
    let labels: Vec<&str> = ticks.iter().map(|tick| tick.label.as_str()).collect();
    // 02:00 does not exist there.
    assert_eq!(
        labels,
        [
            "Sun 28 Mar",
            "01:00",
            "03:00",
            "04:00",
            "05:00",
            "06:00",
            "07:00"
        ]
    );
    assert!(ticks.windows(2).all(|pair| pair[1].x - pair[0].x > 100.0));
}

/// Criterion 6.
#[test]
fn a_year_is_marked_by_months() {
    let ticks = at(Zoom::Year).ruler(WIDTH, NOW, &utc);
    let labels: Vec<&str> = ticks.iter().map(|tick| tick.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Oct", "Nov", "Dec", "2027", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep"
        ]
    );
}

/// Criterion 6: a narrow ruler has fewer marks, which do not run into each other.
#[test]
fn marks_keep_apart_on_a_narrow_ruler() {
    for zoom in [
        Zoom::Hours6,
        Zoom::Day,
        Zoom::Days3,
        Zoom::Days10,
        Zoom::Year,
    ] {
        let ticks = at(zoom).ruler(360.0, NOW, &utc);
        assert!(ticks.len() >= 2, "{zoom:?}");
        assert!(
            ticks.windows(2).all(|pair| pair[1].x - pair[0].x >= 55.0),
            "{zoom:?}"
        );
    }
}

/// Criterion 8.
#[test]
fn the_slider_folds_by_itself_only_while_live_and_not_pinned() {
    let mut slider = Timeline::new();
    assert!(slider.is_open());
    slider.idle();
    assert!(!slider.is_open());
    slider.unfold();
    slider.toggle_pin();
    slider.idle();
    assert!(slider.is_open() && slider.is_pinned());
    slider.toggle_pin();
    slider.step(true, NOW_);
    slider.idle();
    assert!(slider.is_open());
    slider.fold();
    assert!(!slider.is_open());
    assert!(!slider.is_live());
}

/// Criterion 9.
#[test]
fn no_time_can_be_chosen_while_there_is_no_date() {
    let mut slider = Timeline::new();
    slider.step(true, None);
    slider.tap(600.0, WIDTH, None);
    slider.press(None);
    slider.drag(-100.0, WIDTH, None);
    assert!(slider.is_live());
}

/// Criteria 6 and 7: the words for a time.
#[test]
fn a_time_reads_in_its_zone() {
    assert_eq!(clock(NOW, 0), "14:32");
    assert_eq!(clock(NOW, -8 * 3600), "06:32");
    assert_eq!(date(NOW, 0), "Fri 1 Jan");
    assert_eq!(date(NOW, 10 * 3600), "Sat 2 Jan");
    assert_eq!(date(-DAY, 0), "Wed 31 Dec");
    assert_eq!(distance(NOW + DAY + 30 * MINUTE, NOW), "+1 d 0 h");
    assert_eq!(distance(NOW + 2 * HOUR + 5 * MINUTE, NOW), "+2 h 05 min");
    assert_eq!(distance(NOW - 45 * MINUTE, NOW), "-45 min");
}

/// Criterion 7.
#[test]
fn the_face_says_now_and_how_far_the_view_is_from_it() {
    let mut slider = Timeline::new();
    let face = slider.face(WIDTH, NOW_, &|_| -8 * 3600);
    assert_eq!(face.now, "Now 06:32");
    assert_eq!(face.zone, "UTC-8");
    assert_eq!((face.view.as_str(), face.away.as_str()), ("", ""));
    assert!(!face.ticks.is_empty());
    for _ in 0..24 {
        slider.step(true, NOW_);
    }
    let face = slider.face(WIDTH, NOW_, &|_| -8 * 3600);
    assert_eq!(face.view, "Sat 2 Jan 06:32");
    assert_eq!(face.away, "+1 d 0 h · 14:32 UTC");
}

/// Criterion 7: the offset is that of the instant it is written beside.
#[test]
fn each_time_of_the_face_has_its_own_offset() {
    let offset = |t: i64| if t <= NOW { 0 } else { 3600 };
    let mut slider = Timeline::new();
    slider.step(true, NOW_);
    let face = slider.face(WIDTH, NOW_, &offset);
    assert_eq!(face.now, "Now 14:32");
    assert_eq!(face.view, "Fri 1 Jan 16:32");
}

/// Criterion 9.
#[test]
fn the_face_says_that_the_date_is_unknown() {
    let face = Timeline::new().face(WIDTH, None, &utc);
    assert_eq!(face.now, "Date unknown");
    assert_eq!((face.zone.as_str(), face.view.as_str()), ("", ""));
    assert!(face.ticks.is_empty());
}

/// Criterion 2: a drag that has ended moves nothing.
#[test]
fn a_drag_ends_at_the_release() {
    let mut slider = Timeline::new();
    slider.press(NOW_);
    slider.release();
    slider.drag(-100.0, WIDTH, NOW_);
    assert!(slider.is_live());
}

/// Criterion 5: a finger that comes down for a pinch is not a tap or a drag.
#[test]
fn a_pinch_takes_back_what_its_first_finger_did() {
    let mut slider = Timeline::new();
    slider.press(NOW_);
    slider.tap(600.0, WIDTH, NOW_);
    slider.release();
    slider.pinch_start();
    assert!(slider.is_live());
    // A tap on its own stays.
    slider.press(NOW_);
    slider.tap(600.0, WIDTH, NOW_);
    slider.release();
    slider.press(NOW_);
    slider.release();
    slider.pinch_start();
    assert_eq!(slider.view(NOW), NOW + 8 * HOUR);
    // A settled tap is not taken back by a pinch elsewhere.
    slider.go_live();
    slider.press(NOW_);
    slider.tap(600.0, WIDTH, NOW_);
    slider.release();
    slider.settle();
    slider.pinch_start();
    assert_eq!(slider.view(NOW), NOW + 8 * HOUR);
}

/// Criterion 5: a trackpad's small steps add up to a notch, and one swipe is one change.
#[test]
fn a_wheel_changes_the_span_once_for_each_notch() {
    let mut slider = Timeline::new();
    slider.wheel(25.0);
    slider.wheel(25.0);
    assert_eq!(slider.zoom(), Zoom::Day);
    slider.wheel(25.0);
    assert_eq!(slider.zoom(), Zoom::Hours6);
    slider.wheel(-600.0);
    assert_eq!(slider.zoom(), Zoom::Day);
    slider.wheel(40.0);
    slider.wheel(-60.0);
    assert_eq!(slider.zoom(), Zoom::Days3);
    slider.wheel(f64::NAN);
    assert_eq!(slider.zoom(), Zoom::Days3);
}

/// Criterion 6: the hour that comes twice is marked twice.
#[test]
fn the_marks_go_through_the_repeated_hour() {
    // Europe goes back at 2027-10-31T01:00Z: 03:00 becomes 02:00.
    let change = 1_824_944_400_000;
    let offset = move |t: i64| if t < change { 7200 } else { 3600 };
    let ticks = at(Zoom::Hours6).ruler(WIDTH, change, &offset);
    let labels: Vec<&str> = ticks.iter().map(|tick| tick.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "01:00", "02:00", "02:00", "03:00", "04:00", "05:00", "06:00"
        ]
    );
}

/// Criterion 6: a day whose midnight the clocks leave out still starts with its date.
#[test]
fn a_day_without_a_midnight_is_still_named() {
    // A zone at UTC that goes forward at 2027-01-02T00:00Z.
    let change = 1_798_848_000_000;
    let offset = move |t: i64| if t < change { 0 } else { 3600 };
    let ticks = at(Zoom::Hours6).ruler(WIDTH, change, &offset);
    assert!(
        ticks
            .iter()
            .any(|tick| tick.major && tick.label == "Sat 2 Jan" && (tick.x - 300.0).abs() < 1e-6),
        "{ticks:?}"
    );
}
