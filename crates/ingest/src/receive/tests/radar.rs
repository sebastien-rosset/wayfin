//! SPEC-0182, criteria 4 and 10: what a radar says, from each protocol.

use std::time::Duration;

use engine_api::{AngleReference, Content, RadarReport, RadarStatus, RadarTrack, Record};

use super::{origin, sentence};
use crate::receive::Sentences;

fn report(body: &str) -> RadarReport {
    let mut lines = Sentences::new(origin());
    let received = lines
        .receive(Duration::ZERO, sentence(body).as_bytes())
        .unwrap_or_else(|e| panic!("{body}: {e:?}"));
    let said = received.into_statements(&engine_api::SourceId::new("gps1"));
    match said.first().map(|s| &s.content) {
        Some(Content::Record(record)) => match record.as_ref() {
            Record::Radar(report) => (**report).clone(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_ttm_is_a_track_with_exactly_what_it_sends() {
    let said = report("RATTM,02,1.43,170.5,T,0.16,264.4,R,1.42,36.9,N,test,T,R,020915,M");
    let RadarReport::Track {
        number,
        name,
        status,
        track,
    } = said
    else {
        panic!("{said:?}");
    };
    assert_eq!((number, name.as_deref()), (2, Some("test")));
    assert_eq!(status, Some(RadarStatus::Tracking));
    assert_eq!(track.distance, Some(1.43 * 1852.0));
    let bearing = track.bearing.expect("bearing");
    assert_eq!(bearing.reference, AngleReference::True);
    assert_eq!(bearing.angle.degrees().round(), 171.0);
    let course = track.course.expect("course");
    assert_eq!(course.reference, AngleReference::Relative);
    assert_eq!(track.cpa, Some(1.42 * 1852.0));
    assert_eq!(track.tcpa, Some(36.9 * 60.0));
}

#[test]
fn a_tll_is_a_position_and_a_tlb_names() {
    let said = report("RATLL,1,3646.54266,N,00235.37778,W,test,020915,L,R");
    assert!(
        matches!(
            said,
            RadarReport::Position {
                number: 1,
                status: Some(RadarStatus::Lost),
                position: Some(_),
                ..
            }
        ),
        "{said:?}"
    );
    assert_eq!(
        report("RATLB,1,XXX,2,YYY"),
        RadarReport::Names(vec![(1, "XXX".to_owned()), (2, "YYY".to_owned())])
    );
}

/// PGN 128520 with these codes in these fields.
fn tracked(codes: &[(&str, u64)]) -> Vec<u8> {
    let definition = &crate::n2k::pgn::definitions(128_520)[0];
    let mut data = vec![0u8; 28];
    for (id, code) in codes {
        let field = definition.fields.iter().find(|f| f.id == *id);
        let field = field.unwrap_or_else(|| panic!("no field {id}"));
        for bit in 0..usize::from(field.bit_length) {
            if (code >> bit) & 1 == 1 {
                let at = usize::from(field.bit_offset) + bit;
                data[at / 8] |= 1 << (at % 8);
            }
        }
    }
    data
}

fn tracked_report(status: u64, reference: u64) -> (u16, Option<RadarStatus>, RadarTrack) {
    let data = tracked(&[
        ("targetId", 7),
        ("trackStatus", status),
        ("bearingReference", reference),
        ("bearing", 15_708),
        ("distance", 185_200),
        ("course", 31_416),
        ("speed", 514),
        ("cpa", 92_600),
        ("tcpa", 360_000),
    ]);
    match crate::receive::radar::track_2000(&data) {
        Some(RadarReport::Track {
            number,
            status,
            track,
            ..
        }) => (number, status, track),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_tracked_target_message_is_a_track() {
    let (number, status, track) = tracked_report(2, 0);
    assert_eq!(number, 7);
    assert_eq!(status, Some(RadarStatus::Tracking));
    assert!((track.distance.expect("distance") - 1852.0).abs() < 0.1);
    assert!((track.speed.expect("speed") - 5.14).abs() < 0.01);
    assert!((track.cpa.expect("cpa") - 926.0).abs() < 0.1);
    assert!((track.tcpa.expect("tcpa") - 360.0).abs() < 0.1);
    let bearing = track.bearing.expect("bearing");
    assert_eq!(bearing.reference, AngleReference::True);
    assert!((bearing.angle.degrees() - 90.0).abs() < 0.01);
    let course = track.course.expect("course");
    assert!((course.angle.degrees() - 180.0).abs() < 0.01);
    for (code, expected) in [
        (0, RadarStatus::Lost),
        (1, RadarStatus::Acquiring),
        (3, RadarStatus::Lost),
    ] {
        assert_eq!(tracked_report(code, 0).1, Some(expected), "{code}");
    }
    let magnetic = tracked_report(2, 1).2.bearing.expect("bearing");
    assert_eq!(magnetic.reference, AngleReference::Magnetic);
    // A bearing from nothing known is not a bearing.
    let unknown = tracked_report(2, 2).2;
    assert_eq!((unknown.bearing, unknown.course), (None, None));
}
