//! SPEC-0034 criteria 1 to 7, 10 and 12: what the codes and fields of a call mean.

use super::*;
use crate::nmea0183::checksum;
use crate::nmea0183::parse::{Sentence, parse};

fn framed(body: &str) -> String {
    format!("${body}*{:02X}", checksum(body))
}

fn dsc(body: &str) -> Dsc {
    match parse(&framed(body)) {
        Ok(Sentence::Dsc(d)) => d,
        other => panic!("expected a DSC from {body}, got {other:?}"),
    }
}

fn dse(body: &str) -> Dse {
    match parse(&framed(body)) {
        Ok(Sentence::Dse(d)) => d,
        other => panic!("expected a DSE from {body}, got {other:?}"),
    }
}

const ALERT: &str = "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,E";
const SELF_CANCEL: &str = "CDDSC,12,3381581370,12,06,00,1423108312,0236,3381581370,,S,";
const POSITION_REPLY: &str = "CDDSC,20,3381581370,00,21,26,1423108312,1902,,,B,E";
const UNIDEN: &str = "CDDSC,12,3081234000,,07,00,0354013946,0657,,,S,E";

fn known(fix: Option<PositionFix>) -> (f64, f64) {
    match fix {
        Some(PositionFix::Known(p)) => (p.latitude_degrees(), p.longitude_degrees()),
        other => panic!("expected a known position, got {other:?}"),
    }
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} is not {b}");
}

// Criteria 1, 2 and 3.
#[test]
fn the_captured_calls() {
    let d = dsc(ALERT);
    assert_eq!(d.format(), Some(Format::Distress));
    assert_eq!(d.address.as_deref(), Some("3380400790"));
    assert_eq!(d.address_mmsi(), Some("338040079"));
    assert_eq!(d.category(), Some(Category::Distress));
    assert_eq!(d.nature_of_distress(), Some(Nature::DisabledAdrift));
    let (lat, lon) = known(d.position());
    close(lat, 42.0 + 31.0 / 60.0);
    close(lon, -(83.0 + 12.0 / 60.0));
    assert_eq!(
        d.time(),
        Some(TimeFix::Known(HourMinute {
            hour: 20,
            minute: 19
        }))
    );
    assert_eq!(d.end(), Some(EndOfSequence::Other));
    assert!(d.expansion);
    assert!(!d.is_self_cancel());

    let c = dsc(SELF_CANCEL);
    assert!(c.is_self_cancel());
    assert_eq!(c.format(), Some(Format::Distress));
    assert!(!c.expansion);

    let r = dsc(POSITION_REPLY);
    assert_eq!(r.format(), Some(Format::Individual));
    assert_eq!(r.first_telecommand(), Some(21));
    assert_eq!(r.second_code, Some(26));
    assert!(r.carries_position());
    assert!(!r.is_self_cancel());
    assert_eq!(
        r.time(),
        Some(TimeFix::Known(HourMinute {
            hour: 19,
            minute: 2
        }))
    );
    assert_eq!(r.end(), Some(EndOfSequence::Acknowledgement));
    assert_eq!(r.nature_of_distress(), None);

    let u = dsc(UNIDEN);
    assert_eq!(u.category(), None);
    assert_eq!(u.nature_of_distress(), Some(Nature::Undesignated));
    let (lat, lon) = known(u.position());
    close(lat, 35.0 + 40.0 / 60.0);
    close(lon, 139.0 + 46.0 / 60.0);
    assert_eq!(
        u.time(),
        Some(TimeFix::Known(HourMinute {
            hour: 6,
            minute: 57
        }))
    );
}

// Criteria 4, 5 and 6.
#[test]
fn position_and_time_only_for_a_call_that_carries_them() {
    let with = |position: &str, time: &str| {
        dsc(&format!(
            "CDDSC,12,3380400790,12,06,00,{position},{time},,,S,E"
        ))
    };
    // The quadrant picks the hemispheres.
    for (position, north, east) in [
        ("0423108312", true, true),
        ("1423108312", true, false),
        ("2423108312", false, true),
        ("3423108312", false, false),
    ] {
        let (lat, lon) = known(with(position, "2019").position());
        assert_eq!(lat > 0.0, north, "{position}");
        assert_eq!(lon > 0.0, east, "{position}");
        close(lat.abs(), 42.0 + 31.0 / 60.0);
        close(lon.abs(), 83.0 + 12.0 / 60.0);
    }
    // Ten nines: the sender had none. Anything else that is not a position is none at all.
    assert_eq!(
        with("9999999999", "2019").position(),
        Some(PositionFix::NotAvailable)
    );
    for bad in [
        "4423108312", // no such quadrant
        "0913108312", // latitude 91
        "0903100000", // latitude 90 degrees 31 minutes
        "0000018001", // longitude 180 degrees 1 minute
        "0423118312", // longitude 183
        "0426008312", // latitude minutes 60
        "0423108360", // longitude minutes 60
        "0423108312x",
        "04231083120", // eleven digits
        "042310831",   // nine digits
        "abcdefghij",
        "",
    ] {
        assert_eq!(with(bad, "2019").position(), None, "{bad:?}");
    }
    // The limits themselves are positions.
    let (lat, lon) = known(with("0900018000", "2019").position());
    close(lat, 90.0);
    close(lon, 180.0);
    let (lat, lon) = known(with("3000000000", "2019").position());
    close(lat, 0.0);
    close(lon, 0.0);

    // The time: HHMM, 8888 for none.
    assert_eq!(
        with("1423108312", "8888").time(),
        Some(TimeFix::NotAvailable)
    );
    assert_eq!(
        with("1423108312", "0000").time(),
        Some(TimeFix::Known(HourMinute { hour: 0, minute: 0 }))
    );
    assert_eq!(
        with("1423108312", "2359").time(),
        Some(TimeFix::Known(HourMinute {
            hour: 23,
            minute: 59
        }))
    );
    for bad in ["2400", "2060", "201", "20190", "20a9", ""] {
        assert_eq!(with("1423108312", bad).time(), None, "{bad:?}");
    }

    // Not carrying a position: the fields stay text, and are neither a position nor a time.
    let call = dsc("CDDSC,20,3381581370,00,00,26,1423108312,1902,,,S,E");
    assert!(!call.carries_position());
    assert_eq!(call.position(), None);
    assert_eq!(call.time(), None);
    assert_eq!(call.position_field.as_deref(), Some("1423108312"));
    assert_eq!(call.time_field.as_deref(), Some("1902"));
    // A channel is not a position.
    let channel = dsc("CDDSC,20,3381581370,00,00,26,0000000016,,,,S,E");
    assert_eq!(channel.position(), None);
    // An alert with nothing in the field has no position.
    assert_eq!(dsc("CDDSC,12,3380400790,12,06,00,,,,,S,E").position(), None);
    assert_eq!(dsc("CDDSC,12").position(), None);
}

// Criterion 7.
#[test]
fn codes_have_names_and_unknown_codes_are_kept() {
    for (code, format) in [
        (2, Format::Area),
        (12, Format::Distress),
        (14, Format::Group),
        (16, Format::AllShips),
        (20, Format::Individual),
        (23, Format::IndividualAutomatic),
        (0, Format::Other(0)),
        (13, Format::Other(13)),
        (99, Format::Other(99)),
    ] {
        assert_eq!(Format::from_code(code), format, "format {code}");
    }
    for (code, category) in [
        (0, Category::Routine),
        (8, Category::Safety),
        (10, Category::Urgency),
        (12, Category::Distress),
        (1, Category::Other(1)),
        (99, Category::Other(99)),
    ] {
        assert_eq!(Category::from_code(code), category, "category {code}");
    }
    for (code, nature) in [
        (0, Nature::FireOrExplosion),
        (1, Nature::Flooding),
        (2, Nature::Collision),
        (3, Nature::Grounding),
        (4, Nature::Listing),
        (5, Nature::Sinking),
        (6, Nature::DisabledAdrift),
        (7, Nature::Undesignated),
        (8, Nature::AbandoningShip),
        (9, Nature::Piracy),
        (10, Nature::ManOverboard),
        (11, Nature::Other(11)),
        (12, Nature::Other(12)),
        (99, Nature::Other(99)),
    ] {
        assert_eq!(Nature::from_code(code), nature, "nature {code}");
    }
    // The letters.
    for (letter, end) in [
        ("R", EndOfSequence::AcknowledgementRequested),
        ("B", EndOfSequence::Acknowledgement),
        ("S", EndOfSequence::Other),
    ] {
        let d = dsc(&format!("CDDSC,12,3380400790,12,06,00,,,,,{letter},"));
        assert_eq!(d.end(), Some(end), "{letter}");
    }
    // An unknown code is kept, not dropped.
    let d = dsc("CDDSC,99,3380400790,77,55,00");
    assert_eq!(d.format(), Some(Format::Other(99)));
    assert_eq!(d.category(), Some(Category::Other(77)));
    assert_eq!(d.format_code, Some(99));
}

// Criterion 9.
#[test]
fn the_mmsi_is_the_first_nine_digits() {
    assert_eq!(address_mmsi("3380400790"), Some("338040079"));
    assert_eq!(address_mmsi("338040079"), Some("338040079"));
    // A tenth digit that is not 0 is not an MMSI followed by the padding.
    assert_eq!(address_mmsi("3380400791"), None);
    assert_eq!(address_mmsi("33804007"), None);
    assert_eq!(address_mmsi("33804007900"), None);
    assert_eq!(address_mmsi("33804007x0"), None);
    assert_eq!(address_mmsi(""), None);
}

// Criterion 10.
#[test]
fn nature_and_telecommand_follow_the_format() {
    // A distress alert: the nature is field 3 and there is no telecommand.
    let alert = dsc(ALERT);
    assert_eq!(alert.nature_of_distress(), Some(Nature::DisabledAdrift));
    assert_eq!(alert.first_telecommand(), None);
    assert!(!alert.is_distress_acknowledgement());

    // Any other call: the nature is field 8 and field 3 is the first telecommand.
    let ack = dsc("CDDSC,16,0000000000,12,10,00,1423108312,2019,3380400790,06,B,E");
    assert_eq!(ack.first_telecommand(), Some(10));
    assert!(ack.is_distress_acknowledgement());
    assert_eq!(ack.nature_of_distress(), Some(Nature::DisabledAdrift));
    assert_eq!(ack.format(), Some(Format::AllShips));

    let other = dsc("CDDSC,20,3381581370,00,26,26,,,,,S,E");
    assert_eq!(other.first_telecommand(), Some(26));
    assert!(!other.is_distress_acknowledgement());
    assert_eq!(other.nature_of_distress(), None);

    // No format at all: neither a nature of distress nor a telecommand is claimed.
    let none = dsc("CDDSC,,3380400790,12,06");
    assert_eq!(none.nature_of_distress(), None);
    assert_eq!(none.first_telecommand(), None);
}

// Criterion 3 of the self-cancel (Decision 4).
#[test]
fn a_self_cancel_is_the_senders_own_distress_mmsi() {
    // The tenth digit of the address and of the distress MMSI is not compared.
    let own = dsc("CDDSC,12,3381581370,12,06,00,,,338158137,,S,");
    assert!(own.is_self_cancel());
    // Someone else's distress is a relay, not a cancel.
    let other = dsc("CDDSC,12,3381581370,12,06,00,,,338040079,,S,");
    assert!(!other.is_self_cancel());
    // Only a distress format can cancel.
    let call = dsc("CDDSC,20,3381581370,12,06,00,,,3381581370,,S,");
    assert!(!call.is_self_cancel());
    // Nothing to compare.
    assert!(!dsc("CDDSC,12,3381581370,12,06,00,,,,,S,").is_self_cancel());
    assert!(!dsc("CDDSC,12,,12,06,00,,,3381581370,,S,").is_self_cancel());
    // Nine-digit forms are compared on their nine digits.
    assert!(dsc("CDDSC,12,338158137,12,06,00,,,3381581370,,S,").is_self_cancel());
}

// Criterion 11.
#[test]
fn enhanced_position() {
    let e = dse("CDDSE,1,1,A,3380400790,00,45894494")
        .enhanced_position()
        .expect("an enhanced position");
    close(e.latitude_minutes, 0.4589);
    close(e.longitude_minutes, 0.4494);
    // Another set before it does not hide it.
    let e = dse("CDDSE,1,1,A,3380400790,01,AB,00,00010002")
        .enhanced_position()
        .expect("an enhanced position");
    close(e.latitude_minutes, 0.0001);
    close(e.longitude_minutes, 0.0002);
    // Eight digits, or none.
    for bad in ["4589449", "458944941", "4589449x", "", "-5894494"] {
        assert_eq!(
            dse(&format!("CDDSE,1,1,A,3380400790,00,{bad}")).enhanced_position(),
            None,
            "{bad:?}"
        );
    }
    assert_eq!(dse("CDDSE,1,1,A,3380400790,00").enhanced_position(), None);
    assert_eq!(
        dse("CDDSE,1,1,A,3380400790,01,45894494").enhanced_position(),
        None
    );
    assert_eq!(dse("CDDSE,1,1,A,3380400790").enhanced_position(), None);
}

// Criterion 12.
#[test]
fn the_dse_refines_the_position() {
    let call = dsc(ALERT);
    let expansion = dse("CDDSE,1,1,A,3380400790,00,45894494");
    let (lat, lon) = known(call.position_with(&expansion));
    close(lat, 42.0 + (31.0 + 0.4589) / 60.0);
    // West: the refinement moves the longitude further from zero.
    close(lon, -(83.0 + (12.0 + 0.4494) / 60.0));

    // In the southern and eastern hemispheres the same minutes are added to the magnitude.
    let south_east = dsc("CDDSC,12,3380400790,12,06,00,2423108312,2019,,,S,E");
    let (lat, lon) = known(south_east.position_with(&expansion));
    close(lat, -(42.0 + (31.0 + 0.4589) / 60.0));
    close(lon, 83.0 + (12.0 + 0.4494) / 60.0);

    // Not refined: another address, no enhanced position, no position.
    let plain = call.position();
    let other = dse("CDDSE,1,1,A,3381581370,00,45894494");
    assert_eq!(call.position_with(&other), plain);
    let without = dse("CDDSE,1,1,A,3380400790,01,45894494");
    assert_eq!(call.position_with(&without), plain);
    assert_eq!(
        dsc("CDDSC,12,3380400790,12,06,00,,,,,S,E").position_with(&expansion),
        None
    );
    // The unknown position stays unknown.
    let unknown = dsc("CDDSC,12,3380400790,12,06,00,9999999999,2019,,,S,E");
    assert_eq!(
        unknown.position_with(&expansion),
        Some(PositionFix::NotAvailable)
    );
    // A DSE with no address is not the call's.
    let nameless = dse("CDDSE,1,1,A,,00,45894494");
    assert_eq!(call.position_with(&nameless), plain);
}

// SPEC-0078 criteria 9 to 11.
#[test]
fn telecommands_and_expansion_codes_have_names() {
    use Telecommand as T;
    let call = |format: &str, first: &str, second: &str| {
        dsc(&format!(
            "CDDSC,{format},3381581370,00,{first},{second},,,,,S,"
        ))
    };
    for (code, name) in [
        ("00", T::FmTelephony),
        ("01", T::FmDuplexTelephony),
        ("03", T::Polling),
        ("04", T::UnableToComply),
        ("05", T::EndOfCall),
        ("06", T::Data),
        ("09", T::SsbTelephony),
        ("10", T::DistressAcknowledgement),
        ("12", T::DistressRelay),
        ("13", T::FecTeleprinter),
        ("15", T::ArqTeleprinter),
        ("18", T::Test),
        ("21", T::ShipPosition),
        ("26", T::NoInformation),
        ("02", T::Other(2)),
    ] {
        assert_eq!(call("20", code, "26").telecommand(), Some(name), "{code}");
    }

    use SecondTelecommand as S;
    for (code, name) in [
        ("00", S::NoReason),
        ("01", S::Congestion),
        ("02", S::Busy),
        ("03", S::Queued),
        ("04", S::StationBarred),
        ("05", S::NoOperator),
        ("06", S::OperatorUnavailable),
        ("07", S::EquipmentDisabled),
        ("08", S::ChannelUnusable),
        ("09", S::ModeUnusable),
        ("10", S::NotPartyToConflict),
        ("11", S::MedicalTransport),
        ("12", S::PayPhone),
        ("13", S::FaxOrData),
        ("26", S::NoInformation),
        ("20", S::Other(20)),
    ] {
        let c = call("20", "00", code);
        assert_eq!(c.second_telecommand(), Some(name), "{code}");
        assert_eq!(c.subsequent_communication(), None, "{code}");
    }

    // An alert, an acknowledgement and a relay carry the subsequent communication instead.
    for (format, first) in [("12", "06"), ("16", "10"), ("16", "12")] {
        let c = call(format, first, "09");
        assert_eq!(
            c.subsequent_communication(),
            Some(T::SsbTelephony),
            "{format} {first}"
        );
        assert_eq!(c.second_telecommand(), None, "{format} {first}");
    }
    assert_eq!(dsc(ALERT).telecommand(), None);
    assert_eq!(dsc(ALERT).subsequent_communication(), Some(T::FmTelephony));
    let empty = dsc("CDDSC,,3381581370,00,21,26,,,,,S,");
    assert_eq!(empty.telecommand(), None);
    assert_eq!(empty.second_telecommand(), None);
    assert_eq!(empty.subsequent_communication(), None);

    use ExpansionData as E;
    let set = dse("CDDSE,1,1,A,3380400790,00,1,01,1,02,1,03,1,04,1,05,1,06,1,07,1");
    let kinds: Vec<_> = set.sets.iter().map(DataSet::kind).collect();
    assert_eq!(
        kinds,
        [
            Some(E::EnhancedPosition),
            Some(E::PositionSource),
            Some(E::Speed),
            Some(E::Course),
            Some(E::StationIdentification),
            Some(E::GeographicArea),
            Some(E::PersonsOnBoard),
            Some(E::Other(7)),
        ]
    );
}
