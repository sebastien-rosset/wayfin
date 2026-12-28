//! SPEC-0182, criteria 4 and 10: what a radar says, from each protocol.

use std::time::Duration;

use engine_api::{AngleReference, Content, RadarReport, RadarStatus, Record};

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
