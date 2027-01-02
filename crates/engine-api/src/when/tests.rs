//! SPEC-0293: the text form of a time.

#![allow(clippy::expect_used)]

use super::*;

fn clock(text: &str) -> i64 {
    utc_millis(text).expect("a date and time")
}

fn local(text: &str, zone: Zone) -> When {
    When::Local {
        clock: clock(text),
        zone,
    }
}

fn named(name: &str) -> Zone {
    Zone::Named(name.to_owned())
}

/// SPEC-0293, criterion 10.
#[test]
fn each_text_form_reads_as_it_says() {
    let brest = Position::from_degrees(47.6, -122.3).expect("position");
    let two = "2027-06-01T14:00:00Z";
    for (text, when) in [
        ("now", When::Now),
        (
            "2027-06-01T21:00Z",
            When::Utc(clock("2027-06-01T21:00:00Z")),
        ),
        (
            "2027-06-01T21:00:05.250Z",
            When::Utc(clock("2027-06-01T21:00:05.250Z")),
        ),
        ("2027-06-01T14:00-07:00", local(two, Zone::Offset(-25_200))),
        ("2027-06-01T14:00+05:45", local(two, Zone::Offset(20_700))),
        (
            "2027-06-01T14:00[America/Los_Angeles]",
            local(two, named("America/Los_Angeles")),
        ),
        (
            "2027-06-01T14:00-07:00[America/Los_Angeles]",
            local(
                two,
                Zone::NamedOffset {
                    name: "America/Los_Angeles".to_owned(),
                    offset: -25_200,
                },
            ),
        ),
        (
            "2027-06-01T14:00[@47.6,-122.3]",
            local(two, Zone::At(brest)),
        ),
        ("2027-06-01T14:00:00[display]", local(two, Zone::Display)),
    ] {
        assert_eq!(text.parse::<When>(), Ok(when), "{text}");
    }
}

/// SPEC-0293, criteria 4, 9 and 10.
#[test]
fn a_text_that_names_no_instant_is_refused() {
    for (text, why) in [
        ("", WhenTextError::Form),
        ("today", WhenTextError::Form),
        ("2027-06-01T14:00", WhenTextError::NoZone),
        ("2027-06-01", WhenTextError::NoTime),
        ("2027-06-01Z", WhenTextError::NoTime),
        ("14:00Z", WhenTextError::Form),
        ("2027-02-30T14:00Z", WhenTextError::NoSuchDate),
        ("2027-06-01T24:00Z", WhenTextError::NoSuchDate),
        ("2027-06-01T14:00+14:01", WhenTextError::Offset),
        ("2027-06-01T14:00-12:01", WhenTextError::Offset),
        ("2027-06-01T14:00+02:75", WhenTextError::Offset),
        ("2027-06-01T14:00[]", WhenTextError::Form),
        ("2027-06-01T14:00[@91,0]", WhenTextError::Position),
        ("2027-06-01T14:00Z[Europe/Paris]", WhenTextError::Form),
        ("2027-06-01T14:00+02:00[display]", WhenTextError::Form),
        ("2027-06-01T14:00+02:00[@1,2]", WhenTextError::Form),
        ("2027-06-01T14:00Z ", WhenTextError::Form),
        ("２０２７-06-01T14:00Z", WhenTextError::Form),
    ] {
        assert_eq!(text.parse::<When>(), Err(why), "{text:?}");
    }
}

/// SPEC-0293, criteria 10 and 17.
#[test]
fn a_time_from_now_reads_as_milliseconds_ahead_or_back() {
    assert_eq!("now+2:30".parse(), Ok(When::FromNow(9_000_000)));
    assert_eq!("now-0:15".parse(), Ok(When::FromNow(-900_000)));
    assert_eq!("now+1000:00".parse(), Ok(When::FromNow(3_600_000_000)));
    for text in [
        "now+",
        "now+2",
        "now+2:5",
        "now+2:60",
        "now+12345:00",
        "now 2:30",
        "nows",
    ] {
        assert_eq!(text.parse::<When>(), Err(WhenTextError::Form), "{text}");
    }
}
