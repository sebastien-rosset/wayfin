//! Tests for SPEC-0070 criteria 1 to 7 and 9, group B: notices, routes, texts and signals.

use super::super::tests::*;
use super::super::*;
use super::*;
use crate::nmea0183::ais::tests::W;

fn sample(carrier: Carrier, function: u8, bits: W) -> Sample {
    Sample {
        carrier,
        area: 1,
        function,
        bits,
    }
}

/// The two forms of the messages that have both, by their function numbers.
fn forms(broadcast: u8, addressed: u8) -> [(Carrier, u8); 2] {
    [(BROADCAST, broadcast), (ADDRESSED, addressed)]
}

pub(in super::super) fn samples() -> Vec<Sample> {
    let mut samples = vec![
        sample(BROADCAST, 0, text_bits()),
        sample(ADDRESSED, 0, text_bits()),
        sample(BROADCAST, 13, closed_bits()),
        sample(BROADCAST, 19, signal_bits()),
    ];
    for (carrier, function) in forms(22, 23) {
        samples.push(sample(carrier, function, notice_bits(&every_shape())));
    }
    for (carrier, function) in forms(27, 28) {
        samples.push(sample(carrier, function, route_bits(&[point(1)])));
    }
    for (carrier, function) in forms(29, 30) {
        samples.push(sample(carrier, function, linked_bits()));
    }
    samples
}

// --- notices --------------------------------------------------------------------------------------

/// A notice up to its shapes.
fn header(kind: u64, minutes: u64) -> W {
    let mut w = W::default();
    w.u(777, 10).u(kind, 7);
    w.u(7, 4).u(17, 5).u(13, 5).u(42, 6).u(minutes, 18);
    w
}

fn notice_bits(shapes: &[W]) -> W {
    let mut w = header(26, 90);
    for shape in shapes {
        assert_eq!(shape.len(), 87);
        w.0.extend(&shape.0);
    }
    w
}

/// The spare bits of a shape are set, because nothing looks at them.
fn shape_of(mut w: W) -> W {
    assert!(w.len() <= 87);
    w.0.resize(87, true);
    w
}

fn start_of(kind: u64, scale: u64) -> W {
    let mut w = W::default();
    w.u(kind, 3).u(scale, 2);
    w
}

fn centred(kind: u64, scale: u64) -> W {
    let mut w = start_of(kind, scale);
    w.i(-1_500_003, 25).i(2_000_001, 24).u(4, 3);
    w
}

fn circle() -> W {
    let mut w = centred(0, 1);
    w.u(250, 12);
    shape_of(w)
}

fn rectangle() -> W {
    let mut w = centred(1, 2);
    w.u(25, 8).u(35, 8).u(45, 9);
    shape_of(w)
}

fn sector() -> W {
    let mut w = centred(2, 3);
    w.u(9, 12).u(100, 9).u(120, 9);
    shape_of(w)
}

fn path_bits(kind: u64, scale: u64, steps: &[(u64, u64)]) -> W {
    let mut w = start_of(kind, scale);
    for (half_degrees, distance) in steps {
        w.u(*half_degrees, 10).u(*distance, 10);
    }
    while w.len() < 85 {
        w.u(720, 10).u(0, 10);
    }
    shape_of(w)
}

fn text_shape() -> W {
    let mut w = W::default();
    w.u(5, 3).t("KEEP CLEAR", 14);
    shape_of(w)
}

fn every_shape() -> Vec<W> {
    vec![
        circle(),
        path_bits(3, 0, &[(181, 100), (183, 200), (719, 300), (0, 400)]),
        path_bits(3, 1, &[(91, 50)]),
        rectangle(),
        sector(),
        circle(),
        path_bits(4, 2, &[(10, 1), (20, 2), (30, 3)]),
        path_bits(4, 3, &[(720, 4)]),
        text_shape(),
    ]
}

fn center() -> Option<Position> {
    place(2_000_001.0 / 60_000.0, -1_500_003.0 / 60_000.0)
}

fn step(direction: f64, distance: f64) -> Step {
    Step {
        direction: degrees(direction),
        distance,
    }
}

fn read_notice(bits: W) -> Notice {
    match sample(BROADCAST, 22, W::default()).with(bits) {
        Some(Application::Notice(notice)) => notice,
        other => panic!("not a notice: {other:?}"),
    }
}

#[test]
fn a_notice_gives_every_field_and_shape() {
    let expected = Notice {
        linkage: 777,
        kind: 26,
        start: month_day_time(7, 17, 13, 42),
        lasting: Lasting::Seconds(5400.0),
        shapes: vec![
            Shape::Circle {
                center: center(),
                radius: 2500.0,
            },
            Shape::Line(Path {
                start: center(),
                continues: false,
                steps: vec![
                    step(90.5, 100.0),
                    step(91.5, 200.0),
                    step(359.5, 300.0),
                    step(0.0, 400.0),
                ],
            }),
            Shape::Line(Path {
                start: center(),
                continues: true,
                steps: vec![step(45.5, 500.0)],
            }),
            Shape::Rectangle {
                corner: center(),
                east: 2500.0,
                north: 3500.0,
                turned: degrees(45.0),
            },
            Shape::Sector {
                center: center(),
                radius: 9000.0,
                left: degrees(100.0),
                right: degrees(120.0),
            },
            Shape::Circle {
                center: center(),
                radius: 2500.0,
            },
            Shape::Polygon(Path {
                start: center(),
                continues: false,
                steps: vec![step(5.0, 100.0), step(10.0, 200.0), step(15.0, 300.0)],
            }),
            Shape::Polygon(Path {
                start: center(),
                continues: true,
                steps: vec![Step {
                    direction: None,
                    distance: 4000.0,
                }],
            }),
            Shape::Text(Some("KEEP CLEAR".into())),
        ],
    };
    assert_eq!(read_notice(notice_bits(&every_shape())), expected);
    let addressed = sample(ADDRESSED, 23, notice_bits(&every_shape()));
    assert_eq!(addressed.read(), Some(Application::Notice(expected)));
}

#[test]
fn a_notice_without_values() {
    let mut w = W::default();
    w.u(0, 10).u(127, 7);
    w.u(0, 4).u(0, 5).u(24, 5).u(60, 6).u(262_143, 18);
    let nowhere = |kind: u64| {
        let mut w = start_of(kind, 0);
        w.i(181 * 60_000, 25).i(91 * 60_000, 24).u(4, 3);
        w
    };
    let mut point = nowhere(0);
    point.u(0, 12);
    let mut line = nowhere(1);
    line.u(0, 8).u(0, 8).u(360, 9);
    let mut sector = nowhere(2);
    sector.u(0, 12).u(360, 9).u(511, 9);
    for shape in [
        shape_of(point),
        path_bits(3, 0, &[]),
        shape_of(line),
        shape_of(sector),
        shape_of(start_of(5, 0)),
    ] {
        w.0.extend(&shape.0);
    }
    // The text is `@` in its first character: 5 in 3 bits, 0 in 2, and the rest set.
    let last = w.len() - 87;
    let w = change(w, last + 3, 6, 0);
    let expected = Notice {
        linkage: 0,
        kind: 127,
        start: Moment::default(),
        lasting: Lasting::Unknown,
        shapes: vec![
            Shape::Circle {
                center: None,
                radius: 0.0,
            },
            Shape::Line(Path {
                start: None,
                continues: false,
                steps: vec![],
            }),
            Shape::Rectangle {
                corner: None,
                east: 0.0,
                north: 0.0,
                turned: None,
            },
            Shape::Sector {
                center: None,
                radius: 0.0,
                left: None,
                right: None,
            },
            Shape::Text(None),
        ],
    };
    assert_eq!(read_notice(w), expected);
}

#[test]
fn a_notice_has_up_to_ten_shapes() {
    let count = |application: &Application| match application {
        Application::Notice(notice) => notice.shapes.len(),
        other => panic!("not a notice: {other:?}"),
    };
    for (carrier, function) in forms(22, 23) {
        sample(carrier, function, header(26, 90)).check_parts(&circle(), 10, count);
    }
}

#[test]
fn a_line_needs_a_point_or_a_line_before_it() {
    let message = sample(BROADCAST, 22, W::default());
    let read = |shapes: &[W]| message.with(notice_bits(shapes)).is_some();
    let line = || path_bits(3, 0, &[(181, 100)]);
    let polygon = || path_bits(4, 0, &[(181, 100)]);
    assert!(read(&[circle(), line(), line(), line()]));
    assert!(read(&[circle(), polygon(), polygon()]));
    for path in [line, polygon] as [fn() -> W; 2] {
        assert!(!read(&[path()]));
        assert!(!read(&[rectangle(), path()]));
        assert!(!read(&[sector(), path()]));
        assert!(!read(&[text_shape(), path()]));
    }
    assert!(!read(&[circle(), line(), polygon()]));
    assert!(!read(&[circle(), polygon(), line()]));
}

#[test]
fn points_after_the_first_that_is_missing_are_not_read() {
    let line = path_bits(3, 0, &[(10, 1), (20, 0), (30, 3)]);
    let notice = read_notice(notice_bits(&[circle(), line]));
    let Shape::Line(path) = &notice.shapes[1] else {
        panic!("not a line");
    };
    assert_eq!(path.steps, [step(5.0, 1.0)]);
}

#[test]
fn a_reserved_shape_or_a_wrong_time_is_another_message() {
    let message = sample(BROADCAST, 22, W::default());
    for kind in [6, 7] {
        let shape = shape_of(start_of(kind, 0));
        assert_eq!(message.with(notice_bits(&[circle(), shape])), None);
    }
    for (start, len, value) in [(17, 4, 13), (17, 4, 15), (26, 5, 25), (31, 6, 61)] {
        let bits = change(notice_bits(&[circle()]), start, len, value);
        assert_eq!(message.with(bits), None);
    }
    // A coordinate out of range, in each of the three shapes that have one.
    for shape in [circle(), rectangle(), sector()] {
        for (start, len, value) in [(60, 25, 180 * 60_000 + 1), (85, 24, -5_400_001)] {
            let bits = change(notice_bits(&[W(shape.0.clone())]), start, len, value);
            assert_eq!(message.with(bits), None, "{start}");
        }
    }
}

#[test]
fn a_notice_is_cancelled_by_its_duration_or_its_kind() {
    for (kind, minutes) in [(26, 0), (126, 90), (126, 262_143), (126, 0)] {
        let mut bits = header(kind, minutes);
        // It needs no shape.
        for more in [0, 1, 87] {
            bits.0.extend(vec![false; more]);
            let notice = read_notice(W(bits.0.clone()));
            assert_eq!(notice.lasting, Lasting::Cancelled);
            assert_eq!(notice.linkage, 777);
            assert_eq!(notice.shapes, []);
        }
        let mut bits = header(kind, minutes);
        bits.0.extend(&circle().0);
        assert_eq!(read_notice(bits).shapes.len(), 1);
        let mut bits = header(kind, minutes);
        bits.0.extend(&circle().0[..60]);
        // Nor one that is whole, or known.
        assert_eq!(read_notice(bits).shapes, []);
        let mut bits = header(kind, minutes);
        bits.0.extend(&shape_of(start_of(7, 0)).0);
        assert_eq!(read_notice(bits).shapes, []);
    }
}

#[test]
fn the_names_of_notices() {
    let named = (0..=u8::MAX).filter(|kind| notice_name(*kind).is_some());
    let reserved: Vec<u8> = [22, 31, 39]
        .into_iter()
        .chain(46..=55)
        .chain(59..=63)
        .chain(77..=79)
        .chain([86, 87, 109, 110, 111, 113])
        .chain(115..=119)
        .chain([123, 124])
        .chain(127..=u8::MAX)
        .collect();
    let expected = (0..=u8::MAX).filter(|kind| !reserved.contains(kind));
    assert!(named.eq(expected));
    for (kind, part) in [
        (0, "habitat"),
        (19, "harbour closed"),
        (26, "high wind"),
        (38, "mines"),
        (45, "transfer"),
        (58, "level 3"),
        (74, "person overboard"),
        (85, "proceed to berth"),
        (108, "fully open"),
        (112, "icing"),
        (122, "through ice"),
        (126, "cancellation"),
    ] {
        assert!(notice_name(kind).unwrap().contains(part), "{kind}");
    }
}

// --- routes ---------------------------------------------------------------------------------------

fn point(index: i64) -> W {
    let mut w = W::default();
    w.i(-15_000_003 - index, 28).i(20_000_001 + index, 27);
    w
}

fn route_header(kind: u64, minutes: u64, points: u64) -> W {
    let mut w = W::default();
    w.u(777, 10).u(1, 3).u(kind, 5);
    w.u(7, 4).u(17, 5).u(13, 5).u(42, 6);
    w.u(minutes, 18).u(points, 5);
    w
}

fn route_bits(points: &[W]) -> W {
    let mut w = route_header(2, 90, points.len() as u64);
    points.iter().for_each(|point| w.0.extend(&point.0));
    w
}

fn read_route(bits: W) -> Route {
    match sample(BROADCAST, 27, W::default()).with(bits) {
        Some(Application::Route(route)) => route,
        other => panic!("not a route: {other:?}"),
    }
}

#[test]
fn a_route_gives_every_field() {
    let place = |index: f64| {
        place(
            (20_000_001.0 + index) / 600_000.0,
            (-15_000_003.0 - index) / 600_000.0,
        )
    };
    let expected = Route {
        linkage: 777,
        sender: 1,
        kind: Some(2),
        start: month_day_time(7, 17, 13, 42),
        lasting: Lasting::Seconds(5400.0),
        points: vec![place(1.0), place(2.0), place(3.0)],
    };
    let bits = || route_bits(&[point(1), point(2), point(3)]);
    assert_eq!(read_route(bits()), expected);
    let addressed = sample(ADDRESSED, 28, bits());
    assert_eq!(addressed.read(), Some(Application::Route(expected.clone())));
    // The count that the sender gives changes nothing.
    for count in [0, 1, 17, 31] {
        assert_eq!(read_route(change(bits(), 56, 5, count)), expected);
    }
}

#[test]
fn a_route_without_values() {
    let mut w = W::default();
    w.u(0, 10).u(0, 3).u(0, 5);
    w.u(0, 4).u(0, 5).u(24, 5).u(60, 6).u(262_143, 18).u(1, 5);
    w.i(181 * 600_000, 28).i(91 * 600_000, 27);
    let expected = Route {
        linkage: 0,
        sender: 0,
        kind: None,
        start: Moment::default(),
        lasting: Lasting::Unknown,
        points: vec![None],
    };
    assert_eq!(read_route(w), expected);
}

#[test]
fn a_route_has_up_to_sixteen_points() {
    let count = |application: &Application| match application {
        Application::Route(route) => route.points.len(),
        other => panic!("not a route: {other:?}"),
    };
    for (carrier, function) in forms(27, 28) {
        sample(carrier, function, route_header(2, 90, 1)).check_parts(&point(1), 16, count);
    }
    let mut far = W::default();
    far.i(180 * 600_000 + 1, 28).i(0, 27);
    let message = sample(BROADCAST, 27, W::default());
    assert_eq!(message.with(route_bits(&[point(1), far])), None);
}

#[test]
fn a_route_is_cancelled_by_its_duration_or_its_kind() {
    for (kind, minutes) in [(2, 0), (31, 90), (31, 262_143)] {
        let route = read_route(route_header(kind, minutes, 0));
        assert_eq!(route.lasting, Lasting::Cancelled);
        assert_eq!(route.kind, Some(kind as u8));
        assert_eq!(route.points, []);
        let mut bits = route_header(kind, minutes, 1);
        bits.0.extend(&point(1).0);
        assert_eq!(read_route(W(bits.0.clone())).points.len(), 1);
        bits.0.pop();
        assert_eq!(read_route(bits).points, []);
    }
}

// --- texts ----------------------------------------------------------------------------------------

fn linked_bits() -> W {
    let mut w = W::default();
    w.u(777, 10).t("LOCK CLOSED UNTIL NOON", 22);
    w
}

fn text_bits() -> W {
    let mut w = W::default();
    w.u(1, 1).u(1234, 11).t("PLEASE CALL", 11);
    w
}

/// The text of `message` when it is `header`, then six-bit `text`, then `more` bits.
fn text_of(message: &Sample, header: usize, text: &str, more: &[bool]) -> Option<String> {
    let mut w = W(vec![true; header]);
    w.t(text, text.len());
    w.0.extend(more);
    message.with(w).map(|application| match application {
        Application::LinkedText(text) => text.text,
        Application::Text(text) => text.text,
        other => panic!("not a text: {other:?}"),
    })
}

#[test]
fn texts_give_every_field() {
    for (carrier, function) in forms(29, 30) {
        let expected = Application::LinkedText(LinkedText {
            linkage: 777,
            text: "LOCK CLOSED UNTIL NOON".into(),
        });
        assert_eq!(
            sample(carrier, function, linked_bits()).read(),
            Some(expected)
        );
    }
    for (carrier, function) in forms(0, 0) {
        let text = |asked: i64, sequence: i64| {
            let bits = change(change(text_bits(), 0, 1, asked), 1, 11, sequence);
            sample(carrier, function, bits).read()
        };
        let expected = |receipt_asked, sequence| {
            Some(Application::Text(Text {
                receipt_asked: Some(receipt_asked),
                sequence,
                text: "PLEASE CALL".into(),
            }))
        };
        assert_eq!(text(1, 1234), expected(true, Some(1234)));
        assert_eq!(text(0, 0), expected(false, None));
    }
}

#[test]
fn a_text_in_a_slot_message_has_no_bit_for_a_receipt() {
    let mut w = W::default();
    w.u(1234, 11).t("PLEASE CALL", 11);
    for addressed in [false, true] {
        let carrier = Carrier {
            addressed,
            slot: true,
        };
        let expected = Application::Text(Text {
            receipt_asked: None,
            sequence: Some(1234),
            text: "PLEASE CALL".into(),
        });
        assert_eq!(read(carrier, 1, 0, &w.bits()), Some(expected));
    }
}

#[test]
fn a_text_has_the_characters_that_are_whole() {
    let linked = sample(BROADCAST, 29, W::default());
    let plain = sample(ADDRESSED, 0, W::default());
    for (message, header) in [(linked, 10), (plain, 12)] {
        let text = |text: &str, more: &[bool]| text_of(&message, header, text, more);
        assert_eq!(text("A", &[]).as_deref(), Some("A"));
        assert_eq!(text("AB  ", &[]).as_deref(), Some("AB"));
        assert_eq!(text("AB@C", &[]).as_deref(), Some("AB"));
        assert_eq!(text("@", &[]).as_deref(), Some(""));
        assert_eq!(text("AB", &[true; 5]).as_deref(), Some("AB"));
        assert_eq!(text("AB", &[true; 6]).as_deref(), Some("AB?"));
        assert_eq!(text("", &[]), None);
        assert_eq!(text("", &[true; 5]), None);
        let long = "X".repeat(161);
        assert_eq!(text(&long, &[]), Some(long.clone()));
    }
}

// --- a closed fairway and a signal ----------------------------------------------------------------

fn closed_bits() -> W {
    let mut w = W::default();
    w.t("REGATTA", 20).t("BUOY 7", 20).t("PIER 2", 20);
    w.u(25, 10).u(3, 2);
    w.u(17, 5).u(7, 4).u(13, 5).u(42, 6);
    w.u(18, 5).u(8, 4).u(14, 5).u(43, 6);
    w
}

fn closed(bits: W) -> FairwayClosed {
    match sample(BROADCAST, 13, W::default()).with(bits) {
        Some(Application::FairwayClosed(closed)) => *closed,
        other => panic!("not a closed fairway: {other:?}"),
    }
}

#[test]
fn a_closed_fairway_gives_every_field() {
    let expected = FairwayClosed {
        reason: Some("REGATTA".into()),
        from: Some("BUOY 7".into()),
        to: Some("PIER 2".into()),
        radius: Some(25.0 * 185.2),
        start: month_day_time(7, 17, 13, 42),
        end: month_day_time(8, 18, 14, 43),
    };
    assert_eq!(closed(closed_bits()), expected);
    sample(BROADCAST, 13, closed_bits()).check_length(4);

    let radius = |raw: i64, unit: i64| {
        closed(change(change(closed_bits(), 360, 10, raw), 370, 2, unit)).radius
    };
    assert_eq!(radius(1000, 0), Some(1000.0));
    assert_eq!(radius(3, 1), Some(3000.0));
    assert_eq!(radius(3, 2), Some(5556.0));
    assert_eq!(radius(1001, 0), None);
    assert_eq!(radius(1023, 0), None);
}

#[test]
fn a_closed_fairway_without_values() {
    let mut w = W::default();
    w.t("", 60).u(1023, 10).u(0, 2);
    for _ in 0..2 {
        w.u(0, 5).u(0, 4).u(24, 5).u(60, 6);
    }
    let expected = FairwayClosed {
        reason: None,
        from: None,
        to: None,
        radius: None,
        start: Moment::default(),
        end: Moment::default(),
    };
    assert_eq!(closed(w), expected);
}

fn signal_bits() -> W {
    let mut w = W::default();
    w.u(777, 10).t("NORTH ENTRANCE", 20);
    w.i(-1_500_003, 25).i(2_000_001, 24);
    w.u(1, 2).u(3, 5).u(13, 5).u(42, 6).u(2, 5);
    w
}

#[test]
fn a_signal_gives_every_field() {
    let expected = TrafficSignal {
        linkage: 777,
        station: Some("NORTH ENTRANCE".into()),
        position: center(),
        state: Some(1),
        signal: Some(3),
        next_time: Moment {
            hour: Some(13),
            minute: Some(42),
            ..Moment::default()
        },
        next_signal: Some(2),
    };
    let message = sample(BROADCAST, 19, signal_bits());
    let expected = Application::TrafficSignal(Box::new(expected));
    assert_eq!(message.read(), Some(expected));
    message.check_length(102);
}

#[test]
fn a_signal_without_values() {
    let mut w = W::default();
    w.u(0, 10).t("", 20);
    w.i(181 * 60_000, 25).i(91 * 60_000, 24);
    w.u(0, 2).u(0, 5).u(24, 5).u(60, 6).u(0, 5);
    let expected = TrafficSignal {
        linkage: 0,
        station: None,
        position: None,
        state: None,
        signal: None,
        next_time: Moment::default(),
        next_signal: None,
    };
    let expected = Application::TrafficSignal(Box::new(expected));
    assert_eq!(sample(BROADCAST, 19, w).read(), Some(expected));
}

#[test]
fn the_names_of_signals() {
    assert_eq!(signal_name(0), None);
    assert!(signal_name(1).unwrap().starts_with("IALA 1:"));
    assert!(signal_name(6).unwrap().starts_with("IALA 2a:"));
    assert!(signal_name(7).unwrap().starts_with("IALA 5a:"));
    assert!(signal_name(8).unwrap().starts_with("Japan I:"));
    assert!(signal_name(13).unwrap().starts_with("Japan X:"));
    assert_eq!(signal_name(14), None);
}
