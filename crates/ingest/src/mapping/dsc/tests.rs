//! SPEC-0109: what the alerts are told of a sentence.

use std::time::Duration;

use engine_api::{Call, CallCategory, CallFormat};
use navcore::dsc_calls::CallNews;

use crate::mapping::Origin;
use crate::receive::{Received, Sentences};

fn heard(body: &str) -> Call {
    let mut sentences = Sentences::new(Origin::new("vhf"));
    let sum = body.bytes().fold(0_u8, |sum, byte| sum ^ byte);
    let line = format!("${body}*{sum:02X}");
    let Ok(Received::Calls(news)) = sentences.receive(Duration::ZERO, line.as_bytes()) else {
        panic!("a call: {body}");
    };
    let Some(CallNews::Received(call)) = news.into_iter().next() else {
        panic!("received: {body}");
    };
    call
}

#[test]
fn an_acknowledgement_of_its_own_distress_is_a_cancel() {
    let own = heard("CDDSC,16,3380400790,12,10,00,,,3380400790,06,S,");
    assert!(own.cancelled && own.acknowledgement);
    let other = heard("CDDSC,16,0023200000,12,10,00,,,3380400790,06,S,");
    assert!(!other.cancelled && other.acknowledgement);
    assert_eq!(other.in_distress, Some(338_040_079));
}

#[test]
fn a_relay_names_whom_it_says_and_nobody_otherwise() {
    let named = heard("CDDSC,16,0023200000,12,12,00,,,3380400790,05,S,");
    assert!(named.relay);
    assert_eq!(named.in_distress, Some(338_040_079));
    let unnamed = heard("CDDSC,16,0023200000,12,12,00,,,,05,S,");
    assert_eq!(unnamed.in_distress, None);
}

#[test]
fn what_was_not_known_to_the_sender_is_absent() {
    let call = heard("CDDSC,12,3380400790,12,06,00,9999999999,8888,,,S,");
    assert_eq!(call.format, CallFormat::Distress);
    assert_eq!((call.position, call.time), (None, None));
    assert_eq!(call.in_distress, Some(338_040_079));
}

#[test]
fn urgency_and_safety_keep_their_category() {
    for (code, category) in [("10", CallCategory::Urgency), ("08", CallCategory::Safety)] {
        let call = heard(&format!("CDDSC,16,3380400790,{code},00,00,,,,,S,"));
        assert_eq!(call.category, Some(category));
        assert_eq!(call.caller, Some(338_040_079));
    }
}
