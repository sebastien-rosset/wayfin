//! SPEC-0170, criteria 3 to 7 and 10.

use engine_api::MagneticLeg;
use ingest::n2k::pgn::{Value, decode};
use ingest::nmea0183::parse::{Apb, Bearing, BearingReference, Bod, Bwr, Rmb};
use ingest::output::Outgoing;

use super::*;

const SENTENCES: [CourseSentence; 5] = [
    CourseSentence::Apb,
    CourseSentence::Rmb,
    CourseSentence::Xte,
    CourseSentence::Bod,
    CourseSentence::Bearing,
];

/// A leg whose point is at 045 true and track 050, with 10 degrees east or no variation.
fn leg(variation: bool) -> ActiveCourse {
    let mut course = course(LegMethod::Rhumb, SteerTo::Port, "MARK");
    course.values.as_mut().expect("values").magnetic = variation.then(|| MagneticLeg {
        variation: Angle::from_degrees(10.0),
        bearing: Angle::from_degrees(35.0),
        track: Angle::from_degrees(40.0),
    });
    course
}

fn output(bearings: Option<CourseBearings>) -> Alone {
    let mut output = CourseOutput::default();
    if let Some(bearings) = bearings {
        output.set_bearings(bearings);
    }
    output.choose(Some((0, SENTENCES.to_vec())));
    Alone {
        output,
        alerts: Alerts::default(),
    }
}

fn is(got: Option<Bearing>, degrees: f64, reference: BearingReference) -> bool {
    got.is_some_and(|got| got.reference == reference && (got.angle.degrees() - degrees).abs() < 0.1)
}

struct All {
    apb: Option<Apb>,
    rmb: Option<Rmb>,
    xte: bool,
    bod: Option<Bod>,
    bwr: Option<Bwr>,
}

fn all(said: Vec<Said>) -> All {
    let mut all = All {
        apb: None,
        rmb: None,
        xte: false,
        bod: None,
        bwr: None,
    };
    for sentence in said {
        match sentence {
            Said::Apb(apb) => all.apb = Some(apb),
            Said::Rmb(rmb) => all.rmb = Some(rmb),
            Said::Xte(_) => all.xte = true,
            Said::Bod(bod) => all.bod = Some(bod),
            Said::Bwr(bwr) => all.bwr = Some(bwr),
            other => panic!("{other:?}"),
        }
    }
    all
}

/// The three bearings of APB.
fn of_apb(apb: &Apb) -> [Option<Bearing>; 3] {
    let Validity::Valid(data) = &apb.status else {
        panic!("void");
    };
    [
        data.bearing_origin_to_destination,
        data.bearing_to_destination,
        data.heading_to_steer,
    ]
}

fn says(all: &All, reference: BearingReference, track: f64, bearing: f64) {
    let [origin, to, steer] = of_apb(all.apb.as_ref().expect("apb"));
    assert!(is(origin, track, reference), "{origin:?}");
    assert!(is(to, bearing, reference), "{to:?}");
    assert!(is(steer, bearing, reference), "{steer:?}");
}

/// RMB is true by definition, BOD and BWR have a field for each.
fn others(all: &All, magnetic: Option<(f64, f64)>) {
    let Some(Rmb {
        status: Validity::Valid(rmb),
        ..
    }) = &all.rmb
    else {
        panic!("no rmb");
    };
    assert!(
        rmb.bearing
            .is_some_and(|b| (b.degrees() - 45.0).abs() < 0.1)
    );
    let bod = all.bod.as_ref().expect("bod");
    assert!(
        bod.bearing_true
            .is_some_and(|b| (b.degrees() - 50.0).abs() < 0.1)
    );
    let Some(Bwr {
        status: Validity::Valid(bwr),
        ..
    }) = &all.bwr
    else {
        panic!("no bwr");
    };
    assert!(
        bwr.bearing_true
            .is_some_and(|b| (b.degrees() - 45.0).abs() < 0.1)
    );
    let got = bod.bearing_magnetic.zip(bwr.bearing_magnetic);
    assert_eq!(got.is_some(), magnetic.is_some(), "{got:?}");
    if let Some(((track, bearing), (of_bod, of_bwr))) = magnetic.zip(got) {
        assert!((of_bod.degrees() - track).abs() < 0.1);
        assert!((of_bwr.degrees() - bearing).abs() < 0.1);
    }
}

#[test]
fn bearings_are_magnetic_unless_the_connection_says_true() {
    for bearings in [None, Some(CourseBearings::Magnetic)] {
        let said = all(output(bearings).step(&leg(true), Some(0), 1000));
        says(&said, BearingReference::Magnetic, 40.0, 35.0);
        others(&said, Some((40.0, 35.0)));
    }
    let said = all(output(Some(CourseBearings::True)).step(&leg(true), Some(0), 1000));
    says(&said, BearingReference::True, 50.0, 45.0);
    others(&said, Some((40.0, 35.0)));
}

#[test]
fn true_bearings_need_no_variation() {
    let said = all(output(Some(CourseBearings::True)).step(&leg(false), Some(0), 1000));
    says(&said, BearingReference::True, 50.0, 45.0);
    others(&said, None);
}

#[test]
fn a_change_of_reference_is_followed_at_the_next_sentence() {
    let mut out = output(None);
    let first = all(out.step(&leg(true), Some(0), 1000));
    says(&first, BearingReference::Magnetic, 40.0, 35.0);
    out.output.set_bearings(CourseBearings::True);
    let then = all(out.step(&leg(true), Some(0), 2000));
    says(&then, BearingReference::True, 50.0, 45.0);
}

#[test]
fn with_no_variation_apb_stops_with_a_caution_and_comes_back() {
    let mut out = output(None);
    let said = all(out.step(&leg(false), Some(0), 1000));
    assert!(said.apb.is_none(), "never true in its place");
    assert!(said.xte);
    others(&said, None);
    assert!(out.cautioned());

    let back = all(out.step(&leg(true), Some(0), 2000));
    says(&back, BearingReference::Magnetic, 40.0, 35.0);
    for millis in [5000, 9000, 14_000] {
        out.step(&leg(true), Some(0), millis);
    }
    assert!(!out.cautioned());
}

/// The reference code and the two bearings of the navigation data that a gateway is given.
fn navigation(
    bearings: CourseBearings,
    variation: bool,
) -> (Option<(u64, f64, f64)>, Vec<u32>, bool) {
    let mut out = output(None);
    out.output.set_bearings(bearings);
    out.output
        .choose_gateway((0, vec![CourseSentence::Xte, CourseSentence::Navigation]));
    out.output.step(
        Some(&leg(variation)),
        Some(Duration::ZERO),
        false,
        &mut out.alerts,
        ms(1000),
    );
    let mut found = None;
    let mut pgns = Vec::new();
    for ready in out.output.take() {
        let Outgoing::Message(message) = ready.outgoing else {
            panic!("not a message");
        };
        pgns.push(message.pgn());
        if message.pgn() != 129_284 {
            continue;
        }
        let decoded = decode(message.pgn(), message.data()).expect("decodes");
        let value = |id: &str| {
            decoded
                .fields
                .iter()
                .find(|f| f.info.id == id)
                .map(|f| f.value.clone())
        };
        let (Some(Value::Code(code)), Some(Value::Number(track)), Some(Value::Number(to))) = (
            value("courseBearingReference"),
            value("bearingOriginToDestinationWaypoint"),
            value("bearingPositionToDestinationWaypoint"),
        ) else {
            panic!("missing fields");
        };
        found = Some((code, track.to_degrees(), to.to_degrees()));
    }
    (found, pgns, out.cautioned())
}

#[test]
fn navigation_data_is_in_the_reference_of_the_connection() {
    for (bearings, want) in [
        (CourseBearings::Magnetic, (1, 40.0, 35.0)),
        (CourseBearings::True, (0, 50.0, 45.0)),
    ] {
        let (found, _, cautioned) = navigation(bearings, true);
        let (code, track, to) = found.expect("navigation data");
        assert_eq!(code, want.0);
        assert!((track - want.1).abs() < 0.1, "{track}");
        assert!((to - want.2).abs() < 0.1, "{to}");
        assert!(!cautioned);
    }
}

#[test]
fn with_no_variation_navigation_data_stops_and_cross_track_goes_on() {
    let (found, pgns, cautioned) = navigation(CourseBearings::Magnetic, false);
    assert_eq!(found, None);
    assert_eq!(pgns, [129_283]);
    assert!(cautioned);
}

#[test]
fn navigation_data_is_magnetic_when_nothing_is_said_and_true_needs_no_variation() {
    let mut out = output(None);
    out.output
        .choose_gateway((0, vec![CourseSentence::Navigation]));
    assert_eq!(reference(&mut out, &leg(true), 1000), Some(1));

    let (found, _, cautioned) = navigation(CourseBearings::True, false);
    assert_eq!(found.expect("navigation data").0, 0);
    assert!(!cautioned);
}

#[test]
fn navigation_data_comes_back_with_the_variation() {
    let mut out = output(None);
    out.output
        .choose_gateway((0, vec![CourseSentence::Navigation]));
    assert_eq!(reference(&mut out, &leg(false), 1000), None);
    assert!(out.cautioned());
    for millis in [2000, 6000, 10_000, 14_000] {
        assert_eq!(reference(&mut out, &leg(true), millis), Some(1));
    }
    assert!(!out.cautioned());
}

/// The reference code of the navigation data of one step.
fn reference(out: &mut Alone, course: &ActiveCourse, millis: u64) -> Option<u64> {
    out.output.step(
        Some(course),
        Some(Duration::ZERO),
        false,
        &mut out.alerts,
        ms(millis),
    );
    out.output.take().into_iter().find_map(|ready| {
        let Outgoing::Message(message) = ready.outgoing else {
            panic!("not a message");
        };
        let decoded = decode(message.pgn(), message.data()).expect("decodes");
        decoded.fields.iter().find_map(|f| match f.value {
            Value::Code(code) if f.info.id == "courseBearingReference" => Some(code),
            _ => None,
        })
    })
}

#[test]
fn a_great_circle_leg_has_both_bearings_in_bwc() {
    let mut course = leg(true);
    course.method = LegMethod::GreatCircle;
    let said = output(None).step(&course, Some(0), 1000);
    let bwc = said.into_iter().find_map(|sentence| match sentence {
        Said::Bwc(bwc) => Some(bwc),
        _ => None,
    });
    let Validity::Valid(data) = bwc.expect("bwc").status else {
        panic!("void");
    };
    assert!(
        data.bearing_true
            .is_some_and(|b| (b.degrees() - 45.0).abs() < 0.1)
    );
    assert!(
        data.bearing_magnetic
            .is_some_and(|b| (b.degrees() - 35.0).abs() < 0.1)
    );
}
