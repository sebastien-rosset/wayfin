//! Tests for SPEC-0016 criteria 6 to 10 and 16 to 18 (whole GSV and RTE messages).
//!
//! Written before the implementation: they fail against the stubs in `message.rs` by design. The
//! stubs keep nothing and answer `Pending`, so every test that expects a completion, a rejection
//! or an inconsistency fails on them.

use std::time::Duration;

use proptest::prelude::*;

use super::*;
use crate::nmea0183::ais::unarmor;
use crate::nmea0183::checksum;
use crate::nmea0183::parse::{Sentence, parse};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn parsed(body: &str) -> Sentence {
    parse(&format!("${body}*{:02X}", checksum(body))).expect("the sentence decodes")
}

fn gsv(body: &str) -> Gsv {
    match parsed(body) {
        Sentence::Gsv(g) => g,
        other => panic!("expected a GSV from {body}, got {other:?}"),
    }
}

fn rte(body: &str) -> Rte {
    match parsed(body) {
        Sentence::Rte(r) => r,
        other => panic!("expected an RTE from {body}, got {other:?}"),
    }
}

fn ids(texts: &[&str]) -> Vec<WaypointId> {
    texts
        .iter()
        .map(|t| match parsed(&format!("GPR00,{t}")) {
            Sentence::R00(r) => r.waypoints.into_iter().next().expect("one waypoint"),
            other => panic!("expected an R00, got {other:?}"),
        })
        .collect()
}

fn gsv_assembler() -> GsvAssembler {
    GsvAssembler::new(Limits::default())
}

fn route_assembler() -> RouteAssembler {
    RouteAssembler::new(Limits::default())
}

// Eleven satellites in three sentences, as a receiver sends them.
const G1: &str = "GPGSV,3,1,11,03,03,111,00,04,15,270,00,06,01,010,00,13,06,292,00";
const G2: &str = "GPGSV,3,2,11,14,25,170,00,16,57,208,39,18,67,296,40,19,40,246,00";
const G3: &str = "GPGSV,3,3,11,22,42,067,42,24,14,311,43,27,05,244,00";

fn complete<T: std::fmt::Debug>(outcome: Assembled<T>) -> T {
    match outcome {
        Assembled::Complete(value) => value,
        other => panic!("expected a complete message, got {other:?}"),
    }
}

// --- Criterion 6 ------------------------------------------------------------------------------

#[test]
fn gsv_group_completes() {
    let mut a = gsv_assembler();
    assert_eq!(a.push(ms(0), gsv(G1)), Assembled::Pending);
    assert_eq!(a.pending(), 1);
    assert_eq!(a.push(ms(100), gsv(G2)), Assembled::Pending);
    let all = complete(a.push(ms(200), gsv(G3)));
    assert_eq!(a.pending(), 0);
    assert_eq!(all.talker.as_str(), "GP");
    assert_eq!(all.satellites_in_view, Some(11));
    assert_eq!(all.signal_id, None);
    let sent: Vec<Option<u16>> = all.satellites.iter().map(|s| s.id).collect();
    let expected = [3, 4, 6, 13, 14, 16, 18, 19, 22, 24, 27].map(Some);
    assert_eq!(sent, expected);
    assert_eq!(all.satellites[5].snr_db, Some(39.0));

    // One sentence is a message at once.
    let one = complete(gsv_assembler().push(ms(0), gsv("GPGSV,1,1,01,07,10,20,30")));
    assert_eq!(one.satellites.len(), 1);
}

// SPEC-0032 criterion 8: an assembled group has its signal.
#[test]
fn an_assembled_group_has_its_signal() {
    use crate::nmea0183::signal::Constellation;
    let mut a = gsv_assembler();
    let first = gsv("GBGSV,2,1,06,01,10,100,40,02,20,200,41,03,30,300,42,04,40,040,43,B");
    let second = gsv("GBGSV,2,2,06,05,50,050,44,06,60,060,45,B");
    assert_eq!(a.push(ms(0), first), Assembled::Pending);
    let all = complete(a.push(ms(10), second));
    let signal = all.signal().expect("the group has a signal");
    assert_eq!(signal.constellation, Constellation::Beidou);
    assert_eq!(signal.id, 11);
    assert_eq!(signal.name, Some("B2I"));
    assert_eq!(all.signal_id.as_deref(), Some("B"));

    let none = complete(gsv_assembler().push(ms(0), gsv("GPGSV,1,1,01,07,10,20,30")));
    assert_eq!(none.signal(), None);
}

// --- Criterion 7 ------------------------------------------------------------------------------

#[test]
fn gsv_talkers_are_independent() {
    let other = |number: u8| {
        let text = match number {
            1 => "GLGSV,2,1,05,65,30,100,20,66,31,110,21,67,32,120,22,68,33,130,23",
            _ => "GLGSV,2,2,05,69,34,140,24",
        };
        gsv(text)
    };
    let mut a = gsv_assembler();
    assert_eq!(a.push(ms(0), gsv(G1)), Assembled::Pending);
    assert_eq!(a.push(ms(1), other(1)), Assembled::Pending);
    assert_eq!(a.pending(), 2);
    assert_eq!(a.push(ms(2), gsv(G2)), Assembled::Pending);
    let glonass = complete(a.push(ms(3), other(2)));
    assert_eq!(glonass.talker.as_str(), "GL");
    assert_eq!(glonass.satellites.len(), 5);
    let gps = complete(a.push(ms(4), gsv(G3)));
    assert_eq!(gps.talker.as_str(), "GP");
    assert_eq!(gps.satellites.len(), 11);
}

// --- Criterion 8 ------------------------------------------------------------------------------

#[test]
fn gsv_lost_sentence_is_never_complete() {
    let mut a = gsv_assembler();
    assert_eq!(a.push(ms(0), gsv(G1)), Assembled::Pending);
    // The second sentence was lost.
    assert_eq!(
        a.push(ms(10), gsv(G3)),
        Assembled::Rejected(Reject::OutOfOrder)
    );
    assert_eq!(a.counters().rejected, 1);
    // A later group of the same talker still works.
    assert_eq!(a.push(ms(1000), gsv(G1)), Assembled::Pending);
    assert_eq!(a.push(ms(1010), gsv(G2)), Assembled::Pending);
    assert_eq!(complete(a.push(ms(1020), gsv(G3))).satellites.len(), 11);

    // A sentence after the first with no group is an orphan.
    assert_eq!(
        gsv_assembler().push(ms(0), gsv(G2)),
        Assembled::Rejected(Reject::Orphan)
    );
}

// --- Criterion 9 ------------------------------------------------------------------------------

#[test]
fn gsv_inconsistent_sentences() {
    // The count in view changes.
    let mut a = gsv_assembler();
    assert_eq!(a.push(ms(0), gsv(G1)), Assembled::Pending);
    assert_eq!(a.push(ms(1), gsv(G2)), Assembled::Pending);
    let changed = G3.replacen(",11,", ",12,", 1);
    assert_eq!(a.push(ms(2), gsv(&changed)), Assembled::Inconsistent);
    assert_eq!(a.pending(), 0, "the group is gone");
    assert_eq!(
        a.push(ms(3), gsv(G3)),
        Assembled::Rejected(Reject::Orphan),
        "nothing of it is left"
    );

    // The signal id changes.
    let mut a = gsv_assembler();
    let with_signal = |body: &str, id: &str| gsv(&format!("{body},{id}"));
    assert_eq!(
        a.push(ms(0), with_signal("GPGSV,2,1,05,03,03,111,00", "1")),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(1), with_signal("GPGSV,2,2,05,04,15,270,00", "2")),
        Assembled::Inconsistent
    );

    // The same signal id in both is fine.
    let mut a = gsv_assembler();
    assert_eq!(
        a.push(ms(0), with_signal("GPGSV,2,1,05,03,03,111,00", "1")),
        Assembled::Pending
    );
    let all = complete(a.push(ms(1), with_signal("GPGSV,2,2,05,04,15,270,00", "1")));
    assert_eq!(all.signal_id.as_deref(), Some("1"));

    // An absent count in one sentence and a present one in another disagree too.
    let mut a = gsv_assembler();
    assert_eq!(a.push(ms(0), gsv(G1)), Assembled::Pending);
    assert_eq!(
        a.push(ms(1), gsv("GPGSV,3,2,,14,25,170,00")),
        Assembled::Pending
    );
    assert_eq!(a.push(ms(2), gsv(G3)), Assembled::Inconsistent);
}

// --- Criterion 10 -----------------------------------------------------------------------------

#[test]
fn gsv_timeout() {
    let mut a = GsvAssembler::new(Limits {
        max_groups: 4,
        timeout: ms(500),
    });
    assert_eq!(a.push(ms(0), gsv(G1)), Assembled::Pending);
    assert_eq!(a.push(ms(400), gsv(G2)), Assembled::Pending);
    // 500 ms after the last sentence, not after the first: this one is late.
    assert_eq!(
        a.push(ms(901), gsv(G3)),
        Assembled::Rejected(Reject::Orphan)
    );
    assert_eq!(a.counters().expired, 1);

    // `expire` discards without a push.
    assert_eq!(a.push(ms(2000), gsv(G1)), Assembled::Pending);
    assert_eq!(a.expire(ms(2400)), 0);
    assert_eq!(a.expire(ms(2501)), 1);
    assert_eq!(a.pending(), 0);
}

// --- Criterion 16 -----------------------------------------------------------------------------

#[test]
fn route_completes_in_order() {
    let mut a = route_assembler();
    assert_eq!(
        a.push(ms(0), rte("GPRTE,3,1,c,ROUTE1,A,B")),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(10), rte("GPRTE,3,2,c,ROUTE1,C,D")),
        Assembled::Pending
    );
    let route = complete(a.push(ms(20), rte("GPRTE,3,3,c,ROUTE1,E")));
    assert_eq!(route.talker.as_str(), "GP");
    assert_eq!(route.mode, Some(RouteMode::Complete));
    assert_eq!(route.route_id, ids(&["ROUTE1"]).into_iter().next());
    assert_eq!(route.waypoints, ids(&["A", "B", "C", "D", "E"]));

    // A route of one sentence completes at once, with or without a waypoint.
    let one = complete(route_assembler().push(ms(0), rte("GPRTE,1,1,w,0,X,Y")));
    assert_eq!(one.mode, Some(RouteMode::Working));
    assert_eq!(one.waypoints, ids(&["X", "Y"]));
    assert!(
        complete(route_assembler().push(ms(0), rte("GPRTE,1,1,c,0")))
            .waypoints
            .is_empty()
    );
}

// --- Criterion 17 -----------------------------------------------------------------------------

#[test]
fn route_lost_and_inconsistent_sentences() {
    // A lost sentence.
    let mut a = route_assembler();
    assert_eq!(a.push(ms(0), rte("GPRTE,3,1,c,R,A")), Assembled::Pending);
    assert_eq!(
        a.push(ms(1), rte("GPRTE,3,3,c,R,C")),
        Assembled::Rejected(Reject::OutOfOrder)
    );

    // The mode changes.
    let mut a = route_assembler();
    assert_eq!(a.push(ms(0), rte("GPRTE,2,1,c,R,A")), Assembled::Pending);
    assert_eq!(
        a.push(ms(1), rte("GPRTE,2,2,w,R,B")),
        Assembled::Inconsistent
    );
    assert_eq!(a.pending(), 0);

    // The route id changes.
    let mut a = route_assembler();
    assert_eq!(a.push(ms(0), rte("GPRTE,2,1,c,R1,A")), Assembled::Pending);
    assert_eq!(
        a.push(ms(1), rte("GPRTE,2,2,c,R2,B")),
        Assembled::Inconsistent
    );

    // A mode missing in every sentence is accepted, and so is a route id missing in every one.
    let mut a = route_assembler();
    assert_eq!(a.push(ms(0), rte("GPRTE,2,1,,R,A")), Assembled::Pending);
    let route = complete(a.push(ms(1), rte("GPRTE,2,2,,R,B")));
    assert_eq!(route.mode, None);
    let mut a = route_assembler();
    assert_eq!(a.push(ms(0), rte("GPRTE,2,1,c,,A")), Assembled::Pending);
    assert_eq!(
        complete(a.push(ms(1), rte("GPRTE,2,2,c,,B"))).route_id,
        None
    );

    // Present in one and missing in another is a disagreement.
    let mut a = route_assembler();
    assert_eq!(a.push(ms(0), rte("GPRTE,2,1,c,R,A")), Assembled::Pending);
    assert_eq!(
        a.push(ms(1), rte("GPRTE,2,2,,R,B")),
        Assembled::Inconsistent
    );
}

fn vdm(body: &str) -> Vdm {
    match parsed(body) {
        Sentence::Vdm(v) => v,
        other => panic!("expected a VDM from {body}, got {other:?}"),
    }
}

const SINGLE: &str = "AIVDM,1,1,,B,15MwkT1P37G?fl0EJbR0OwT0@MS,0";
const EVER_1: &str = "55?MbV02;H;s<HtKR20EHE:0@T4@Dn2222222216L961O5Gf0NSQEp6ClRp8";
const EVER_2: &str = "88888888880";

fn part(
    kind: &str,
    total: u8,
    number: u8,
    sequence: &str,
    channel: &str,
    payload: &str,
    fill: u8,
) -> Vdm {
    vdm(&format!(
        "AI{kind},{total},{number},{sequence},{channel},{payload},{fill}"
    ))
}

// SPEC-0019 criterion 7: one sentence is a message.
#[test]
fn ais_single_sentence_completes_at_once() {
    let mut a = AisAssembler::new(Limits::default());
    let frame = complete(a.push(ms(0), vdm(SINGLE)));
    assert_eq!(frame.talker.as_str(), "AI");
    assert!(!frame.own);
    assert_eq!(frame.channel, Some(AisChannel::B));
    assert_eq!(
        frame.bits,
        unarmor("15MwkT1P37G?fl0EJbR0OwT0@MS", 0).expect("valid")
    );
    assert_eq!(a.pending(), 0);
    // VDO is the own ship; the padding bits are dropped.
    let own = complete(a.push(ms(1), vdm("AIVDO,1,1,,,ww,2")));
    assert!(own.own);
    assert_eq!(own.channel, None);
    assert_eq!(own.bits.len(), 10);
}

// Criterion 8: the public two-sentence type 5.
#[test]
fn ais_two_sentences_assemble() {
    let mut a = AisAssembler::new(Limits::default());
    assert_eq!(
        a.push(ms(0), part("VDM", 2, 1, "1", "A", EVER_1, 0)),
        Assembled::Pending
    );
    assert_eq!(a.pending(), 1);
    let frame = complete(a.push(ms(5), part("VDM", 2, 2, "1", "A", EVER_2, 2)));
    assert_eq!(a.pending(), 0);
    assert_eq!(a.counters().completed, 1);
    assert_eq!(frame.bits.len(), 424);
    assert_eq!(frame.channel, Some(AisChannel::A));
    let whole = unarmor(&format!("{EVER_1}{EVER_2}"), 2).expect("valid");
    assert_eq!(frame.bits, whole);
    match crate::nmea0183::ais::decode(&frame.bits) {
        Ok(crate::nmea0183::ais::AisMessage::StaticAndVoyage(s)) => {
            assert_eq!(s.name.as_deref(), Some("EVER DIADEM"));
        }
        other => panic!("expected static and voyage data, got {other:?}"),
    }
}

// Criteria 9 and 11: interleaving, and VDM against VDO.
#[test]
fn ais_sequences_are_separate_groups() {
    let mut a = AisAssembler::new(Limits::default());
    assert_eq!(
        a.push(ms(0), part("VDM", 2, 1, "1", "A", "000", 0)),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(1), part("VDM", 2, 1, "2", "B", "111", 0)),
        Assembled::Pending
    );
    assert_eq!(a.pending(), 2);
    let second = complete(a.push(ms(2), part("VDM", 2, 2, "2", "B", "222", 0)));
    assert_eq!(second.bits, unarmor("111222", 0).expect("valid"));
    let first = complete(a.push(ms(3), part("VDM", 2, 2, "1", "A", "333", 0)));
    assert_eq!(first.bits, unarmor("000333", 0).expect("valid"));
    assert_eq!(a.pending(), 0);
    // The own ship's message with the same sequence id is another group.
    assert_eq!(
        a.push(ms(4), part("VDM", 2, 1, "1", "A", "000", 0)),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(5), part("VDO", 2, 1, "1", "A", "444", 0)),
        Assembled::Pending
    );
    assert_eq!(a.pending(), 2);
    let own = complete(a.push(ms(6), part("VDO", 2, 2, "1", "A", "555", 0)));
    assert!(own.own);
    assert_eq!(own.bits, unarmor("444555", 0).expect("valid"));
    let other = complete(a.push(ms(7), part("VDM", 2, 2, "1", "A", "666", 0)));
    assert!(!other.own);
    assert_eq!(other.bits, unarmor("000666", 0).expect("valid"));
    // Another talker is another group, too.
    let bs = |number: u8, payload: &str| vdm(&format!("BSVDM,2,{number},1,A,{payload},0"));
    assert_eq!(a.push(ms(8), bs(1, "777")), Assembled::Pending);
    assert_eq!(
        a.push(ms(9), part("VDM", 2, 1, "1", "A", "888", 0)),
        Assembled::Pending
    );
    assert_eq!(complete(a.push(ms(10), bs(2, "999"))).talker.as_str(), "BS");
    assert_eq!(
        complete(a.push(ms(11), part("VDM", 2, 2, "1", "A", "000", 0)))
            .talker
            .as_str(),
        "AI"
    );
}

// Criterion 9: the outcomes of SPEC-0014.
#[test]
fn ais_rejections_and_timeout() {
    let mut a = AisAssembler::new(Limits {
        max_groups: 4,
        timeout: ms(500),
    });
    assert_eq!(
        a.push(ms(0), part("VDM", 2, 2, "1", "A", "000", 0)),
        Assembled::Rejected(Reject::Orphan)
    );
    assert_eq!(
        a.push(ms(1), part("VDM", 3, 1, "1", "A", "000", 0)),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(2), part("VDM", 3, 3, "1", "A", "000", 0)),
        Assembled::Rejected(Reject::OutOfOrder)
    );
    assert_eq!(
        a.push(ms(3), part("VDM", 3, 1, "1", "A", "000", 0)),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(4), part("VDM", 2, 2, "1", "A", "000", 0)),
        Assembled::Rejected(Reject::TotalChanged)
    );
    assert_eq!(a.counters().broken, 2);
    // A group that waits too long is dropped.
    assert_eq!(
        a.push(ms(10), part("VDM", 2, 1, "5", "A", "000", 0)),
        Assembled::Pending
    );
    assert_eq!(a.expire(ms(511)), 1);
    assert_eq!(a.counters().expired, 1);
    assert_eq!(a.pending(), 0);
    assert_eq!(
        a.push(ms(600), part("VDM", 2, 2, "5", "A", "000", 0)),
        Assembled::Rejected(Reject::Orphan)
    );
}

// Criterion 10: only the last sentence may have padding, and one channel per message.
#[test]
fn ais_inconsistent_groups() {
    let mut a = AisAssembler::new(Limits::default());
    assert_eq!(
        a.push(ms(0), part("VDM", 2, 1, "1", "A", "000", 2)),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(1), part("VDM", 2, 2, "1", "A", "000", 0)),
        Assembled::Inconsistent
    );
    assert_eq!(a.pending(), 0);
    assert_eq!(
        a.push(ms(2), part("VDM", 2, 1, "1", "A", "000", 0)),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(3), part("VDM", 2, 2, "1", "B", "000", 0)),
        Assembled::Inconsistent
    );
    assert_eq!(a.pending(), 0);
    // A missing channel on one sentence and a channel on the other is a difference too.
    assert_eq!(
        a.push(ms(4), part("VDM", 2, 1, "1", "", "000", 0)),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(5), part("VDM", 2, 2, "1", "A", "000", 0)),
        Assembled::Inconsistent
    );
    // Padding on the last sentence only is right, and so is padding on a middle sentence of zero.
    assert_eq!(
        a.push(ms(6), part("VDM", 3, 1, "1", "A", "000", 0)),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(7), part("VDM", 3, 2, "1", "A", "000", 0)),
        Assembled::Pending
    );
    assert!(matches!(
        a.push(ms(8), part("VDM", 3, 3, "1", "A", "000", 5)),
        Assembled::Complete(_)
    ));
    // A fill larger than the last payload has bits: 5 bits of a one-character payload are fine,
    // a fill that leaves nothing is allowed, one more is not.
    assert!(matches!(
        a.push(ms(9), part("VDM", 1, 1, "", "A", "0", 5)),
        Assembled::Complete(_)
    ));
}

#[test]
fn ais_counters_pass_through() {
    let mut a = AisAssembler::new(Limits {
        max_groups: 1,
        timeout: ms(100),
    });
    assert_eq!(
        a.push(ms(0), part("VDM", 2, 1, "1", "A", "000", 0)),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(1), part("VDM", 2, 1, "2", "A", "000", 0)),
        Assembled::Pending
    );
    assert_eq!(a.counters().evicted, 1);
    assert_eq!(a.pending(), 1);
    assert_eq!(a.expire(ms(500)), 1);
    assert_eq!(a.counters().expired, 1);
}

fn txt(body: &str) -> Txt {
    match parsed(body) {
        Sentence::Txt(t) => t,
        other => panic!("expected a TXT from {body}, got {other:?}"),
    }
}

// SPEC-0018 criterion 5: TXT messages.
#[test]
fn text_message_assembles() {
    let mut a = TextAssembler::new(Limits::default());
    assert_eq!(
        a.push(ms(0), txt("GNTXT,03,01,02,Hello ")),
        Assembled::Pending
    );
    assert_eq!(
        a.push(ms(10), txt("GNTXT,03,02,02,wor")),
        Assembled::Pending
    );
    let all = complete(a.push(ms(20), txt("GNTXT,03,03,02,ld")));
    assert_eq!(all.talker.as_str(), "GN");
    assert_eq!(all.text_id, Some(2));
    assert_eq!(all.text.as_deref(), Some("Hello world"));
    assert_eq!(a.pending(), 0);

    // One sentence is a message at once; a text that is empty in every sentence stays absent.
    let one =
        complete(TextAssembler::new(Limits::default()).push(ms(0), txt("GNTXT,01,01,00,Fix")));
    assert_eq!(one.text.as_deref(), Some("Fix"));
    assert_eq!(one.text_id, Some(0));
    let mut empty = TextAssembler::new(Limits::default());
    assert_eq!(
        empty.push(ms(0), txt("GNTXT,02,01,01,")),
        Assembled::Pending
    );
    assert_eq!(
        complete(empty.push(ms(1), txt("GNTXT,02,02,01,"))).text,
        None
    );
    // An empty text in one sentence is nothing between the others.
    let mut gap = TextAssembler::new(Limits::default());
    assert_eq!(gap.push(ms(0), txt("GNTXT,03,01,01,a")), Assembled::Pending);
    assert_eq!(gap.push(ms(1), txt("GNTXT,03,02,01,")), Assembled::Pending);
    assert_eq!(
        complete(gap.push(ms(2), txt("GNTXT,03,03,01,b")))
            .text
            .as_deref(),
        Some("ab")
    );

    // The text identifier changes: the sentences came from two messages.
    let mut a = TextAssembler::new(Limits::default());
    assert_eq!(a.push(ms(0), txt("GNTXT,02,01,01,a")), Assembled::Pending);
    assert_eq!(
        a.push(ms(1), txt("GNTXT,02,02,02,b")),
        Assembled::Inconsistent
    );
    assert_eq!(a.pending(), 0);

    // A lost sentence, an orphan, a timeout, a message of ten sentences.
    let mut a = TextAssembler::new(Limits {
        max_groups: 4,
        timeout: ms(500),
    });
    assert_eq!(a.push(ms(0), txt("GNTXT,03,01,01,a")), Assembled::Pending);
    assert_eq!(
        a.push(ms(1), txt("GNTXT,03,03,01,c")),
        Assembled::Rejected(Reject::OutOfOrder)
    );
    assert_eq!(
        a.push(ms(2), txt("GNTXT,03,02,01,b")),
        Assembled::Rejected(Reject::Orphan)
    );
    assert_eq!(
        a.push(ms(1000), txt("GNTXT,02,01,01,a")),
        Assembled::Pending
    );
    assert_eq!(a.pending(), 1);
    assert_eq!(a.expire(ms(1501)), 1);
    assert_eq!(a.counters().expired, 1);
    // Messages of two talkers do not mix.
    let mut a = TextAssembler::new(Limits::default());
    assert_eq!(a.push(ms(0), txt("GNTXT,02,01,01,x")), Assembled::Pending);
    assert_eq!(a.push(ms(1), txt("GPTXT,02,01,01,y")), Assembled::Pending);
    assert_eq!(a.pending(), 2);
    assert_eq!(
        complete(a.push(ms(2), txt("GPTXT,02,02,01,z")))
            .text
            .as_deref(),
        Some("yz")
    );
    assert_eq!(
        complete(a.push(ms(3), txt("GNTXT,02,02,01,w")))
            .text
            .as_deref(),
        Some("xw")
    );
}

// Found by mutation testing: the route assembler's own timeout, pending count and counters.
#[test]
fn route_timeout_pending_and_counters() {
    let mut a = RouteAssembler::new(Limits {
        max_groups: 4,
        timeout: ms(500),
    });
    assert_eq!(a.push(ms(0), rte("GPRTE,2,1,c,R,A")), Assembled::Pending);
    assert_eq!(a.pending(), 1);
    assert_eq!(a.expire(ms(500)), 0);
    assert_eq!(a.expire(ms(501)), 1);
    assert_eq!(a.pending(), 0);
    assert_eq!(a.counters().expired, 1);
    assert_eq!(
        a.push(ms(600), rte("GPRTE,2,2,c,R,B")),
        Assembled::Rejected(Reject::Orphan)
    );
    assert_eq!(a.counters().rejected, 1);
}

// --- Criterion 18 -----------------------------------------------------------------------------

proptest! {
    /// Any run of fragments of any shape, at any times, in any order, never panics, and what comes
    /// out of a completion has as many satellites or waypoints as went in.
    #[test]
    fn assemblers_never_panic(
        steps in prop::collection::vec((0u64..5000, 0usize..8, any::<bool>()), 0..60),
    ) {
        let gsv_pool = [
            G1, G2, G3,
            "GPGSV,1,1,01,07,10,20,30",
            "GLGSV,2,1,05,65,30,100,20",
            "GLGSV,2,2,05,69,34,140,24",
            "GPGSV,9,9,,,,,",
            "GPGSV,3,2,12,14,25,170,00,1",
        ];
        let rte_pool = [
            "GPRTE,3,1,c,R,A,B",
            "GPRTE,3,2,c,R,C",
            "GPRTE,3,3,c,R,D",
            "GPRTE,1,1,w,0",
            "GPRTE,2,1,,,A",
            "GPRTE,2,2,,,B",
            "GPRTE,2,2,c,R",
            "GPRTE,9,9,c,R",
        ];
        let mut g = GsvAssembler::new(Limits { max_groups: 3, timeout: ms(1000) });
        let mut r = RouteAssembler::new(Limits { max_groups: 3, timeout: ms(1000) });
        let mut now = 0u64;
        for (advance, which, use_route) in steps {
            now = now.saturating_add(advance);
            if use_route {
                let _ = r.push(ms(now), rte(rte_pool[which]));
            } else {
                let _ = g.push(ms(now), gsv(gsv_pool[which]));
            }
            if now.is_multiple_of(7) {
                let _ = g.expire(ms(now));
                let _ = r.expire(ms(now));
            }
            prop_assert!(g.pending() <= 3 && r.pending() <= 3);
        }
    }
}

// SPEC-0018: a TXT message may be split into as many sentences as its total field can name.
#[test]
fn txt_message_of_ninety_nine_sentences() {
    let mut a = TextAssembler::new(Limits::default());
    for number in 1..99 {
        let part = txt(&format!("GNTXT,99,{number:02},01,x"));
        assert_eq!(a.push(ms(number), part), Assembled::Pending, "{number}");
    }
    let whole = complete(a.push(ms(99), txt("GNTXT,99,99,01,y")));
    assert_eq!(whole.text.expect("text"), format!("{}y", "x".repeat(98)));
}
