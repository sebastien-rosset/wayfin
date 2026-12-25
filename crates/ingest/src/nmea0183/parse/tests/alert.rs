//! SPEC-0119: alert sentences.

use super::*;

fn alf(body: &str) -> Alf {
    match parse_body(body) {
        Ok(Sentence::Alf(x)) => x,
        other => panic!("expected an ALF from {body}, got {other:?}"),
    }
}

#[test]
fn alf_reads_an_alert() {
    let a = alf(ALF);
    assert_eq!((a.total_sentences, a.number), (Some(1), Some(1)));
    assert_eq!(a.message_id, Some(0));
    assert_eq!(a.time.map(|t| t.hour), Some(8));
    assert_eq!(a.category, Some(AlertCategory::B));
    assert_eq!(a.priority, Some(AlertPriority::Alarm));
    assert_eq!(a.state, Some(AlertState::Unacknowledged));
    assert_eq!(a.alert.manufacturer.as_deref(), Some("SAL"));
    assert_eq!(a.alert.identifier, Some(1));
    assert_eq!(a.alert.instance, Some(2));
    assert_eq!(a.revision, Some(3));
    assert_eq!(a.escalation, Some(0));
    assert_eq!(a.text.as_deref(), Some("Bilge high"));
    let empty = alf("GPALF,,,,,,,,,,,,,");
    assert_eq!(empty.priority, None);
    assert_eq!(empty.alert.identifier, None);
    assert_eq!(empty.text, None);
}

#[test]
fn alf_accepts_sentence_number_zero() {
    assert_eq!(
        alf("VDALF,1,0,1,220516,B,A,S,SAL,001,1,2,0,t").number,
        Some(0)
    );
}

#[test]
fn alf_keeps_commas_in_the_text() {
    let a = alf("VDALF,1,1,0,081000,B,A,V,SAL,1,2,3,0,Fire, deck 2");
    assert_eq!(a.text.as_deref(), Some("Fire, deck 2"));
}

#[test]
fn alc_reads_every_entry() {
    let Ok(Sentence::Alc(a)) = parse_body("RAALC,02,01,05,02,SAL,1,2,3,,3008,1,1") else {
        panic!("expected an ALC");
    };
    assert_eq!((a.total_sentences, a.number), (Some(2), Some(1)));
    assert_eq!(a.message_id, Some(5));
    assert_eq!(a.entries.len(), 2);
    assert_eq!(a.entries[0].alert.manufacturer.as_deref(), Some("SAL"));
    assert_eq!(a.entries[0].revision, Some(3));
    assert_eq!(a.entries[1].alert.manufacturer, None);
    assert_eq!(a.entries[1].alert.identifier, Some(3008));
    let Ok(Sentence::Alc(none)) = parse_body("RAALC,01,01,05,00") else {
        panic!("expected an ALC");
    };
    assert!(none.entries.is_empty());
}

#[test]
fn alc_count_must_match_its_entries() {
    for body in [
        "RAALC,01,01,05,02,SAL,1,2,3",
        "RAALC,01,01,05,00,SAL,1,2,3",
        "RAALC,01,01,05,01,SAL,1",
        "RAALC,01,01,05,,SAL,1,2,3",
    ] {
        assert!(
            matches!(parse_body(body), Err(ParseError::FieldCount { .. })),
            "{body}"
        );
    }
}

#[test]
fn arc_and_acn_read_the_command() {
    let Ok(Sentence::Arc(refused)) = parse_body(ARC) else {
        panic!("expected an ARC");
    };
    assert_eq!(refused.command, Some(AlertCommand::Acknowledge));
    assert_eq!(refused.alert.identifier, Some(2));
    for (letter, command) in [
        ("A", AlertCommand::Acknowledge),
        ("Q", AlertCommand::Request),
        ("O", AlertCommand::Transfer),
        ("S", AlertCommand::Silence),
    ] {
        let Ok(Sentence::Acn(x)) = parse_body(&format!("RAACN,220516,TCK,002,1,{letter},C")) else {
            panic!("expected an ACN");
        };
        assert_eq!(x.command, Some(command));
        assert_eq!(x.alert.manufacturer.as_deref(), Some("TCK"));
        assert_eq!(x.status_flag.as_deref(), Some("C"));
    }
}

#[test]
fn ala_reads_a_system_alarm() {
    let Ok(Sentence::Ala(a)) = parse_body("FRALA,143955,FR,OT,00,901,N,V,Comm, lost") else {
        panic!("expected an ALA");
    };
    assert_eq!(a.system.as_deref(), Some("FR"));
    assert_eq!(a.subsystem.as_deref(), Some("OT"));
    assert_eq!(a.instance, Some(0));
    assert_eq!(a.alarm_type, Some(901));
    assert_eq!(a.condition.as_deref(), Some("N"));
    assert_eq!(a.acknowledge_state.as_deref(), Some("V"));
    assert_eq!(a.message.as_deref(), Some("Comm, lost"));
}

#[test]
fn alert_letters_and_numbers_are_checked() {
    let bad = |body: &str, error: ParseError| assert_eq!(parse_body(body), Err(error), "{body}");
    bad(
        "VDALF,1,1,0,,X,A,V,SAL,1,2,3,0,t",
        ParseError::InvalidIndicator(Field::AlertCategory),
    );
    bad(
        "VDALF,1,1,0,,B,X,V,SAL,1,2,3,0,t",
        ParseError::InvalidIndicator(Field::AlertPriority),
    );
    bad(
        "VDALF,1,1,0,,B,A,X,SAL,1,2,3,0,t",
        ParseError::InvalidIndicator(Field::AlertState),
    );
    bad(
        "VDALF,3,1,0,,B,A,V,SAL,1,2,3,0,t",
        ParseError::OutOfRange(Field::Total),
    );
    bad(
        "VDALF,1,1,0,,B,A,V,SAL,100000,2,3,0,t",
        ParseError::OutOfRange(Field::AlertIdentifier),
    );
    bad(
        "VDALF,1,1,0,,B,A,V,SAL,1,2,100,0,t",
        ParseError::OutOfRange(Field::Revision),
    );
    bad(
        "RAARC,220516,TCK,002,1,X",
        ParseError::InvalidIndicator(Field::AlertCommand),
    );
    bad(
        "FRALA,143955,FR,OT,00,1000,N,V,t",
        ParseError::OutOfRange(Field::AlertIdentifier),
    );
}

#[test]
fn alf_reads_every_category_priority_and_state() {
    let read = |category: &str, priority: &str, state: &str| {
        let a = alf(&format!(
            "VDALF,1,1,0,,{category},{priority},{state},SAL,1,2,3,0,t"
        ));
        (a.category, a.priority, a.state)
    };
    for (letter, category) in [
        ("A", AlertCategory::A),
        ("B", AlertCategory::B),
        ("C", AlertCategory::C),
    ] {
        assert_eq!(read(letter, "", "").0, Some(category), "{letter}");
    }
    for (letter, priority) in [
        ("E", AlertPriority::Emergency),
        ("A", AlertPriority::Alarm),
        ("W", AlertPriority::Warning),
        ("C", AlertPriority::Caution),
    ] {
        assert_eq!(read("", letter, "").1, Some(priority), "{letter}");
    }
    for (letter, state) in [
        ("A", AlertState::Acknowledged),
        ("S", AlertState::Silenced),
        ("O", AlertState::Transferred),
        ("U", AlertState::RectifiedUnacknowledged),
        ("V", AlertState::Unacknowledged),
        ("N", AlertState::Normal),
    ] {
        assert_eq!(read("", "", letter).2, Some(state), "{letter}");
    }
}
