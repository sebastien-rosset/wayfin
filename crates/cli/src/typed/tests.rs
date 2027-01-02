//! Tests for SPEC-0104, criterion 8: the typed commands.

#![allow(clippy::expect_used)]

use std::cell::RefCell;
use std::io::Cursor;

use super::*;
use engine_api::{AnchorSuggestion, Arrivals, Pace, PointArrival};

/// Refuses every number but 1, and keeps what it was asked.
#[derive(Default)]
struct Taker {
    asked: RefCell<Vec<(&'static str, u64)>>,
    refuses: Option<(NotAcknowledged, NotSilenced)>,
    anchored: RefCell<Vec<String>>,
    anchor_refuses: Option<AnchorRefused>,
    mob_refuses: Option<(NotRaised, NotEnded)>,
    course_refuses: Option<CourseRefused>,
}

impl Taker {
    fn steer(&self, what: String) -> Result<(), CourseRefused> {
        self.anchored.borrow_mut().push(what);
        self.course_refuses.clone().map_or(Ok(()), Err)
    }
}

impl Safety for Taker {
    fn acknowledge(&self, id: AlertId) -> Result<(), NotAcknowledged> {
        self.asked.borrow_mut().push(("ack", id.0));
        self.refuses.map_or(Ok(()), |(why, _)| Err(why))
    }

    fn silence(&self, id: AlertId) -> Result<(), NotSilenced> {
        self.asked.borrow_mut().push(("silence", id.0));
        self.refuses.map_or(Ok(()), |(_, why)| Err(why))
    }

    fn raise_mob(&self) -> Result<(), NotRaised> {
        self.anchored.borrow_mut().push("mob".to_owned());
        self.mob_refuses.map_or(Ok(()), |(why, _)| Err(why))
    }

    fn end_alert(&self, id: AlertId) -> Result<(), NotEnded> {
        self.anchored.borrow_mut().push(format!("end {}", id.0));
        self.mob_refuses.map_or(Ok(()), |(_, why)| Err(why))
    }

    fn set_anchor(&self, anchor: Option<Position>, radius: f64) -> Result<Placed, AnchorRefused> {
        self.anchored
            .borrow_mut()
            .push(format!("set {radius} {}", anchor.is_some()));
        match &self.anchor_refuses {
            Some(why) => Err(why.clone()),
            None if anchor.is_some() => Ok(Placed::Given),
            None => Ok(Placed::AtAntenna),
        }
    }

    fn set_anchor_radius(&self, radius: f64) -> Result<(), AnchorRefused> {
        self.anchored.borrow_mut().push(format!("radius {radius}"));
        self.anchor_refuses.clone().map_or(Ok(()), Err)
    }

    fn set_anchor_sector(&self, sector: Option<AnchorSector>) -> Result<(), AnchorRefused> {
        let degrees = sector.map(|s| (s.from.to_degrees().round(), s.to.to_degrees().round()));
        self.anchored
            .borrow_mut()
            .push(format!("sector {degrees:?}"));
        self.anchor_refuses.clone().map_or(Ok(()), Err)
    }

    fn suggest_anchor_radius(
        &self,
        rode: f64,
        depth: Option<f64>,
    ) -> Result<AnchorSuggestion, AnchorRefused> {
        self.anchored
            .borrow_mut()
            .push(format!("suggest {rode} {depth:?}"));
        self.anchor_refuses.clone().map_or(
            Ok(AnchorSuggestion {
                radius: 45.0,
                depth: depth.unwrap_or(30.0),
                fall: 0.0,
                from_bow: None,
            }),
            Err,
        )
    }

    fn go_to(&self, to: CoursePoint) -> Result<(), CourseRefused> {
        self.steer(format!(
            "goto {} {}",
            to.position.latitude_degrees(),
            to.position.longitude_degrees()
        ))
    }

    fn follow(&self, route: &Id, reversed: bool, first: usize) -> Result<(), CourseRefused> {
        self.steer(format!("follow {} {reversed} {first}", route.as_str()))
    }

    fn next_point(&self) -> Result<(), CourseRefused> {
        self.steer("next".to_owned())
    }

    fn previous_point(&self) -> Result<(), CourseRefused> {
        self.steer("previous".to_owned())
    }

    fn apply_route_changes(&self) -> Result<(), CourseRefused> {
        self.steer("apply".to_owned())
    }

    fn stop_course(&self) -> Result<(), CourseRefused> {
        self.steer("goto off".to_owned())
    }

    fn stop_anchor(&self) -> Result<(), AnchorRefused> {
        self.anchored.borrow_mut().push("off".to_owned());
        self.anchor_refuses.clone().map_or(Ok(()), Err)
    }
}

#[test]
fn the_two_commands_are_done_and_nothing_else() {
    let taker = Taker::default();
    assert_eq!(take(&taker, "ack 3"), Ok(None));
    assert_eq!(take(&taker, "  silence   4 "), Ok(None));
    assert_eq!(*taker.asked.borrow(), [("ack", 3), ("silence", 4)]);
    for line in ["", "ack", "ack x", "ack 1 2", "silence", "quit 1", "1"] {
        assert_eq!(
            take(&taker, line),
            Err(format!(
                "not a command: {line}; the commands are ack N, silence N, mob, end N, \
                 anchor RADIUS [LATITUDE LONGITUDE], anchor radius METRES, anchor sector FROM TO, anchor sector off, anchor suggest RODE [DEPTH], anchor off, \
                 goto LATITUDE LONGITUDE, goto off, follow ROUTE, next, previous, apply and eta [KNOTS]"
            ))
        );
    }
    assert_eq!(taker.asked.borrow().len(), 2);
}

#[test]
fn a_refusal_says_why() {
    use NotAcknowledged as A;
    use NotSilenced as S;
    let cases = [
        (
            A::NoSuchAlert,
            S::NoSuchAlert,
            "no such alert",
            "no such alert",
        ),
        (
            A::Already,
            S::Acknowledged,
            "already acknowledged",
            "already acknowledged",
        ),
        (
            A::EngineStopped,
            S::Ended,
            "the engine stopped",
            "it has ended",
        ),
        (
            A::EngineStopped,
            S::EngineStopped,
            "the engine stopped",
            "the engine stopped",
        ),
    ];
    for (acknowledged, silenced, ack, silence) in cases {
        let taker = Taker {
            refuses: Some((acknowledged, silenced)),
            ..Taker::default()
        };
        assert_eq!(take(&taker, "ack 9"), Err(format!("ack 9: {ack}")));
        assert_eq!(
            take(&taker, "silence 9"),
            Err(format!("silence 9: {silence}"))
        );
    }
}

#[test]
fn a_line_is_read_whatever_its_bytes_and_a_long_one_is_no_command() {
    let mut bytes = b"ack 1\r\n\xe9\n".to_vec();
    bytes.extend(std::iter::repeat_n(b'x', 80));
    bytes.push(b'\n');
    bytes.extend(b"ack 2");
    bytes.extend(std::iter::repeat_n(b' ', 500));
    bytes.extend(b"\nlast");
    let mut input = Cursor::new(bytes);
    let mut line = || next_line(&mut input).expect("read");
    assert_eq!(line().as_deref(), Some("ack 1"));
    assert_eq!(line().as_deref(), Some("\u{fffd}"));
    assert_eq!(line(), Some("x".repeat(80)));
    let long = line().expect("a line");
    assert_eq!(long, format!("ack 2{}...", " ".repeat(76)));
    assert!(take(&Taker::default(), &long).is_err());
    assert_eq!(line().as_deref(), Some("last"));
    assert_eq!(line(), None);
}

// SPEC-0106, criteria 8 and 14.
#[test]
fn the_anchor_commands_are_done_and_a_wrong_one_is_answered() {
    let taker = Taker::default();
    let note = take(&taker, "anchor 40").expect("done").expect("a note");
    assert!(note.contains("at the antenna"), "{note}");
    assert_eq!(take(&taker, "anchor 40 48.5 -4.5"), Ok(None));
    assert_eq!(take(&taker, "anchor radius 60"), Ok(None));
    assert_eq!(take(&taker, "anchor off"), Ok(None));
    assert_eq!(
        *taker.anchored.borrow(),
        ["set 40 false", "set 40 true", "radius 60", "off"]
    );
    for line in [
        "anchor",
        "anchor x",
        "anchor 40 48",
        "anchor 40 48 x",
        "anchor 40 1 2 3",
        "anchor radius",
    ] {
        let why = take(&taker, line).expect_err("refused");
        assert!(why.starts_with("not a command: "), "{why}");
    }
    assert_eq!(
        take(&taker, "anchor 40 95 0"),
        Err("anchor 40 95 0: not a position".to_owned())
    );
    assert_eq!(taker.anchored.borrow().len(), 4);
}

#[test]
fn a_refused_watch_says_why() {
    let cases = [
        (AnchorRefused::Radius, "the radius is from 10 to 500 m"),
        (
            AnchorRefused::NoPosition,
            "there is no position to drop the anchor at",
        ),
        (AnchorRefused::NotWatching, "there is no anchor watch"),
        (
            AnchorRefused::NotSaved("full".to_owned()),
            "the watch could not be saved: full",
        ),
        (AnchorRefused::EngineStopped, "the engine stopped"),
    ];
    for (refused, words) in cases {
        let taker = Taker {
            anchor_refuses: Some(refused),
            ..Taker::default()
        };
        for line in ["anchor 40", "anchor radius 40", "anchor off"] {
            assert_eq!(take(&taker, line), Err(format!("{line}: {words}")));
        }
    }
}

// SPEC-0114, criterion 11.
#[test]
fn the_man_overboard_commands_are_done_or_say_why_not() {
    let taker = Taker::default();
    assert_eq!(take(&taker, "mob"), Ok(None));
    assert_eq!(take(&taker, "end 3"), Ok(None));
    assert_eq!(*taker.anchored.borrow(), ["mob", "end 3"]);
    let cases = [
        (
            (NotRaised::Already, NotEnded::NoSuchAlert),
            ("the man overboard alarm is already on", "no such alert"),
        ),
        (
            (NotRaised::NoRoom, NotEnded::NotByHand),
            ("there is no room for another alert", "it ends by itself"),
        ),
        (
            (NotRaised::EngineStopped, NotEnded::Already),
            ("the engine stopped", "it has ended"),
        ),
        (
            (NotRaised::EngineStopped, NotEnded::EngineStopped),
            ("the engine stopped", "the engine stopped"),
        ),
    ];
    for (refuses, (mob, end)) in cases {
        let taker = Taker {
            mob_refuses: Some(refuses),
            ..Taker::default()
        };
        assert_eq!(take(&taker, "mob"), Err(format!("mob: {mob}")));
        assert_eq!(take(&taker, "end 3"), Err(format!("end 3: {end}")));
    }
}

// SPEC-0143, criterion 12.
#[test]
fn the_course_is_typed() {
    let taker = Taker::default();
    let route = "a".repeat(32);
    for line in [
        "goto 48.5 -4",
        &format!("follow {route}"),
        "next",
        "previous",
        "apply",
        "goto off",
    ] {
        assert_eq!(take(&taker, line), Ok(None), "{line}");
    }
    let followed = format!("follow {route} false 0");
    assert_eq!(
        *taker.anchored.borrow(),
        [
            "goto 48.5 -4",
            followed.as_str(),
            "next",
            "previous",
            "apply",
            "goto off"
        ]
    );
    assert!(take(&taker, "goto 95 0").is_err());
    assert!(take(&taker, "follow north").is_err());
    let refusing = Taker {
        course_refuses: Some(CourseRefused::NoPosition),
        ..Taker::default()
    };
    assert_eq!(
        take(&refusing, "next"),
        Err("next: there is no position".to_owned())
    );
}

/// Answers with one point, and keeps the speed it was asked with.
#[derive(Default)]
struct Times {
    asked: RefCell<Vec<Option<f64>>>,
    refuses: Option<ArrivalsRefused>,
}

impl ArrivalTimes for Times {
    fn course_arrivals(&self, speed: Option<f64>) -> Result<Arrivals, ArrivalsRefused> {
        self.asked.borrow_mut().push(speed);
        if let Some(why) = &self.refuses {
            return Err(why.clone());
        }
        Ok(Arrivals {
            pace: Pace::Given(1.0),
            points: vec![PointArrival {
                position: Position::from_degrees(1.0, 2.0).expect("a position"),
                name: "Two".to_owned(),
                distance: Some(100.0),
                seconds: None,
                at: None,
                local: None,
            }],
        })
    }

    fn route_arrivals(
        &self,
        _: &Id,
        _: bool,
        _: Option<&engine_api::When>,
        _: f64,
    ) -> Result<Arrivals, ArrivalsRefused> {
        Err(ArrivalsRefused::UnknownRoute)
    }

    fn course_positions(
        &self,
        _: &[engine_api::When],
        _: Option<f64>,
    ) -> Result<engine_api::Positions, ArrivalsRefused> {
        Err(ArrivalsRefused::NoCourse)
    }

    fn route_positions(
        &self,
        _: &Id,
        _: bool,
        _: Option<&engine_api::When>,
        _: f64,
        _: &[engine_api::When],
    ) -> Result<engine_api::Positions, ArrivalsRefused> {
        Err(ArrivalsRefused::UnknownRoute)
    }
}

// SPEC-0173, criterion 11.
#[test]
fn eta_asks_for_the_course_at_what_the_boat_does_or_at_a_speed_in_knots() {
    let times = Times::default();
    let printed = eta(&times, "eta").expect("eta").expect("lines");
    assert!(printed.starts_with("eta Two: 100 m"), "{printed}");
    assert!(eta(&times, "  eta   7.2 ").expect("eta").is_ok());
    let asked = times.asked.borrow().clone();
    assert_eq!(asked[0], None);
    let speed = asked[1].expect("a speed");
    assert!((speed - 7.2 * 1852.0 / 3600.0).abs() < 1e-9, "{speed}");
    assert_eq!(eta(&times, "next"), None);
    assert_eq!(eta(&times, "etas"), None);
    assert!(eta(&times, "eta fast").expect("eta").is_err());
    assert!(eta(&times, "eta 5 6").expect("eta").is_err());
}

#[test]
fn eta_says_why_there_is_no_answer() {
    for (why, words) in [
        (ArrivalsRefused::NoCourse, "there is no course"),
        (ArrivalsRefused::Speed, "the speed is from 0.5 to 97 knots"),
        (ArrivalsRefused::EngineStopped, "the engine stopped"),
    ] {
        let times = Times {
            refuses: Some(why),
            ..Times::default()
        };
        assert_eq!(eta(&times, "eta"), Some(Err(format!("eta: {words}"))));
    }
}

// SPEC-0347: the words for a sector and for a suggested radius.
#[test]
fn a_sector_and_a_suggestion_are_typed() {
    let taker = Taker::default();
    for line in ["anchor sector 45 135", "anchor sector off"] {
        assert_eq!(take(&taker, line), Ok(None), "{line}");
    }
    let said = take(&taker, "anchor suggest 50 30").expect("suggested");
    assert!(said.is_some_and(|said| said.contains("45 m")));
    assert_eq!(
        *taker.anchored.borrow(),
        [
            "sector Some((45.0, 135.0))",
            "sector None",
            "suggest 50 Some(30.0)"
        ]
    );
}
