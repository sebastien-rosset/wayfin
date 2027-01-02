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

/// SPEC-0310, criteria 5 and 10.
#[test]
fn each_zoom_has_its_span_step_and_name() {
    let all = [
        Zoom::Hours6,
        Zoom::Day,
        Zoom::Days3,
        Zoom::Days10,
        Zoom::Year,
    ];
    assert_eq!(
        all.map(Zoom::label),
        ["6 h", "1 day", "3 days", "10 days", "1 year"]
    );
    assert_eq!(
        all.map(Zoom::span),
        [6, 24, 72, 240, 8760].map(|hours| hours * HOUR)
    );
    assert!(!Timeline::new().is_pinned());
}

/// SPEC-0310, criteria 2, 5 and 6: the edges of what is taken.
#[test]
fn wild_widths_and_ratios_change_nothing_and_a_notch_is_sixty_pixels() {
    let mut timeline = Timeline::new();
    timeline.tap(5.0, 0.0, NOW_);
    timeline.tap(5.0, -900.0, NOW_);
    assert!(timeline.is_live());
    assert!(timeline.ruler(0.0, NOW, &utc).is_empty());
    assert!(timeline.ruler(-1.0, NOW, &utc).is_empty());
    assert!(timeline.ruler(f64::INFINITY, NOW, &utc).is_empty());
    timeline.pinch_start();
    timeline.pinch(0.0);
    timeline.pinch(-2.0);
    timeline.pinch(f64::INFINITY);
    assert_eq!(timeline.zoom(), Zoom::Day);
    timeline.wheel(-59.0);
    assert_eq!(timeline.zoom(), Zoom::Day);
    timeline.wheel(-1.0);
    assert_eq!(timeline.zoom(), Zoom::Days3);
    // A turn of nothing keeps what has been turned.
    timeline.wheel(40.0);
    timeline.wheel(0.0);
    timeline.wheel(20.0);
    assert_eq!(timeline.zoom(), Zoom::Day);
}

/// A date after `(year, month, day)`, by the rules of the calendar as they are taught.
fn next(year: i64, month: usize, day: i64) -> (i64, usize, i64) {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let lengths = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if day < lengths[month] {
        (year, month, day + 1)
    } else if month < 11 {
        (year, month + 1, 1)
    } else {
        (year + 1, 0, 1)
    }
}

/// SPEC-0310, criterion 7: every day of four centuries and more.
#[test]
fn every_day_is_written_and_counted_as_the_calendar_has_it() {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (mut year, mut month, mut day) = (1970, 0, 1);
    for count in 0..160_000_usize {
        let days = i64::try_from(count).expect("small");
        let written = format!("{} {day} {}", DAYS[count % 7], NAMES[month]);
        assert_eq!(date(days * DAY, 0), written, "day {count}");
        let number = i64::try_from(month).expect("small") + 1;
        assert_eq!(super::calendar::civil(days), (year, number, day));
        if day == 1 {
            assert_eq!(super::calendar::first_of(year, number), days);
        }
        (year, month, day) = next(year, month, day);
    }
}

/// SPEC-0310, criterion 7.
#[test]
fn a_distance_changes_its_words_at_an_hour_and_a_day() {
    let away = |minutes: i64| distance(NOW + minutes * MINUTE, NOW);
    assert_eq!(away(59), "+59 min");
    assert_eq!(away(60), "+1 h 00 min");
    assert_eq!(away(25 * 60), "+1 d 1 h");
    assert_eq!(distance(NOW, NOW), "+0 min");
}

/// SPEC-0310, criterion 6: each distance between marks.
#[test]
fn marks_are_the_least_round_time_apart_that_fits() {
    let quarter = HOUR / 4;
    let steps = [
        quarter,
        2 * quarter,
        HOUR,
        2 * HOUR,
        3 * HOUR,
        6 * HOUR,
        12 * HOUR,
        DAY,
        2 * DAY,
        5 * DAY,
    ];
    for step in steps {
        // 90 pixels for a step, and a ruler of four steps.
        #[allow(clippy::cast_precision_loss)]
        let scale = 90.0 / step as f64;
        let marks = super::marks::marks(0, 4 * step, scale, &utc);
        let at: Vec<i64> = marks.iter().map(|(at, ..)| *at).collect();
        assert_eq!(at, [0, step, 2 * step, 3 * step, 4 * step], "{step}");
    }
    // A day of June 2027 with clocks two hours ahead, marked from its own midnight.
    let east = |_: i64| 7200;
    let midnight = 1_812_060_000_000_i64;
    #[allow(clippy::cast_precision_loss)]
    let scale = 90.0 / (6 * HOUR) as f64;
    let marks = super::marks::marks(midnight, midnight + DAY, scale, &east);
    assert_eq!(marks.len(), 5);
    assert!(marks[0].2 && marks[4].2 && !marks[2].2);
}

/// SPEC-0310, criterion 6: months, each or every second one.
#[test]
fn months_are_marked_each_or_every_second_one() {
    // 2027-01-01 to 2028-01-01.
    let (first, last) = (1_798_761_600_000_i64, 1_830_297_600_000_i64);
    let labels = |pixels: f64| {
        #[allow(clippy::cast_precision_loss)]
        let scale = pixels / (28 * DAY) as f64;
        super::marks::marks(first, last, scale, &utc)
            .into_iter()
            .map(|(_, label, _)| label)
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(50.0).len(), 13);
    assert_eq!(
        labels(49.0),
        ["2027", "Mar", "May", "Jul", "Sep", "Nov", "2028"]
    );
}

/// SPEC-0319, criteria 3 and 4: what the small clock is written from.
#[test]
fn the_face_has_the_bare_time_and_how_far_the_view_is_from_now() {
    let mut slider = Timeline::new();
    let none = |_| 0;
    let now = 1_798_803_000_000;
    let face = slider.face(900.0, Some(now), &none);
    assert_eq!(format!("Now {}", face.clock), face.now);
    assert_eq!(face.distance, "");
    slider.step(true, Some(now));
    let face = slider.face(900.0, Some(now), &none);
    assert!(
        face.away.starts_with(&format!("{} · ", face.distance)),
        "{face:?}"
    );
    assert_eq!(slider.face(900.0, None, &none).clock, "Date unknown");
}
