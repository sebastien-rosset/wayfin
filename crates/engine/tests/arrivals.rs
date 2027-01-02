//! SPEC-0173, criteria 3, 4, 8 and 9, and the course under way: an engine asked through
//! `engine-api` alone.

#![allow(clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use database::library::Library;
use engine_api::{
    ArrivalTimes, ArrivalsRefused, CoursePoint, Engine, Id, Key, Leg, LibraryChange, Pace, Route,
    RoutePoint, Safety, When, Whereabouts,
};
use geodesy::{Position, rhumb_line};

/// 22.4 knots on 084.4, at 48 07.038 N 11 31 E.
const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
const SOG: f64 = 22.4 * 1852.0 / 3600.0;
/// 2027-01-15 and 2027-07-15, 12:00 UTC.
const WINTER: i64 = 1_800_014_400_000;
const SUMMER: i64 = 1_815_652_800_000;

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("a position")
}

/// A route north from Munich to the sea off Iceland: two zones.
fn route(data: &Path) -> (Id, Vec<RoutePoint>) {
    let point = |position, name: &str| RoutePoint {
        extras: Default::default(),
        position,
        name: name.to_owned(),
        waypoint: None,
        leg: Leg::default(),
        margins: None,
    };
    let points = vec![
        point(at(48.2, 11.516_667), "One"),
        point(at(48.3, 11.516_667), "Two"),
        point(at(51.5, -0.1), "Three"),
    ];
    let plan = Route {
        profile: None,
        extras: Default::default(),
        name: "North".to_owned(),
        note: String::new(),
        points: points.clone(),
    };
    let saved = Library::open(data)
        .expect("a library")
        .add_route(&plan)
        .expect("a route");
    (saved.id, points)
}

fn length(from: &RoutePoint, to: &RoutePoint) -> f64 {
    rhumb_line::inverse(from.position, to.position)
        .distance
        .metres()
}

/// An engine that has a fix, and the connection that gave it.
fn under_way(data: &Path) -> (engine::Handle, TcpStream) {
    let (server, address) = listener();
    connect(data, "gps", &tcp(&address));
    let engine = engine::start(data).expect("it starts");
    let mut peer = accept(&server);
    let line = sentence('$', RMC);
    let position = Key::own("navigation.position").expect("a path");
    wait("a position", Duration::from_secs(5), || {
        peer.write_all(line.as_bytes()).expect("written");
        engine.read().get(&position).map(|_| ())
    });
    (engine, peer)
}

/// A new, empty data directory.
fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("arrivals-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("directory");
    directory
}

fn checksum(body: &str) -> u8 {
    body.bytes().fold(0, |sum, byte| sum ^ byte)
}

fn sentence(start: char, body: &str) -> String {
    format!("{start}{body}*{:02X}\r\n", checksum(body))
}

fn connect(data: &Path, id: &str, body: &str) {
    let file = data.join("connections").join(format!("{id}.toml"));
    std::fs::write(file, format!("schema = 1\n{body}\n")).expect("document");
}

fn tcp(address: &str) -> String {
    let (host, port) = address.rsplit_once(':').expect("host:port");
    format!("kind = \"tcp\"\nhost = \"{host}\"\nport = {port}")
}

fn listener() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address").to_string();
    (listener, address)
}

/// What `found` gives once it gives something.
fn wait<T>(what: &str, limit: Duration, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < deadline, "not in {limit:?}: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn accept(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).expect("nonblocking");
    let stream = wait("a connection", Duration::from_secs(5), || {
        listener.accept().ok()
    })
    .0;
    stream.set_nonblocking(false).expect("blocking");
    stream
}

#[test]
fn a_saved_route_has_the_local_time_at_each_point_without_being_followed() {
    let data = data("planned");
    let (id, points) = route(&data);
    let engine = engine::start(&data).expect("it starts");
    let speed = 5.0;
    let found = engine
        .route_arrivals(&id, false, Some(&When::Utc(WINTER)), speed)
        .expect("estimates");
    assert_eq!(found.pace, Pace::Given(speed));
    let names: Vec<&str> = found.points.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["One", "Two", "Three"]);
    let last = &found.points[2];
    let distance = length(&points[0], &points[1]) + length(&points[1], &points[2]);
    assert!((last.distance.expect("distance") - distance).abs() < 1e-6);
    let here = found.points[0].local.as_ref().expect("local time");
    assert_eq!((here.zone.as_str(), here.offset), ("Europe/Berlin", 3600));
    let there = last.local.as_ref().expect("local time");
    assert_eq!((there.zone.as_str(), there.offset), ("Europe/London", 0));
    assert_eq!(there.local_millis, last.at.expect("an arrival"));

    let summer = engine
        .route_arrivals(&id, true, Some(&When::Utc(SUMMER)), speed)
        .expect("estimates");
    assert_eq!(summer.points[0].name, "Three");
    let offsets: Vec<i32> = summer
        .points
        .iter()
        .map(|p| p.local.as_ref().expect("local time").offset)
        .collect();
    assert_eq!(offsets, [3600, 7200, 7200]);

    // Criterion 3: the engine's date, here the computer's clock.
    let before = engine.read().date().millis.expect("a date");
    let now = engine
        .route_arrivals(&id, false, None, speed)
        .expect("estimates");
    let left = now.points[0].at.expect("an arrival");
    assert!((before..before + 60_000).contains(&left), "{left}");
    // Nothing is followed.
    assert!(engine.read().course().is_none());
}

#[test]
fn what_cannot_be_answered_is_refused_with_the_reason() {
    let data = data("refused");
    let (id, _) = route(&data);
    let engine = engine::start(&data).expect("it starts");
    assert_eq!(engine.course_arrivals(None), Err(ArrivalsRefused::NoCourse));
    let unknown = Id::parse(&"f".repeat(32)).expect("an id");
    assert_eq!(
        engine.route_arrivals(&unknown, false, None, 5.0),
        Err(ArrivalsRefused::UnknownRoute)
    );
    for speed in [0.0, 0.2, 51.0, f64::NAN] {
        assert_eq!(
            engine.route_arrivals(&id, false, None, speed),
            Err(ArrivalsRefused::Speed)
        );
        assert_eq!(
            engine.course_arrivals(Some(speed)),
            Err(ArrivalsRefused::Speed)
        );
    }
}

#[test]
fn an_active_route_lists_the_points_still_ahead_from_the_boat() {
    let data = data("active");
    let (id, points) = route(&data);
    let (engine, mut peer) = under_way(&data);
    engine
        .safety("deck")
        .follow(&id, false, 1)
        .expect("followed");
    let distance = engine
        .read()
        .course()
        .and_then(|course| course.values)
        .expect("values")
        .distance;

    let given = engine.course_arrivals(Some(5.0)).expect("estimates");
    let names: Vec<&str> = given.points.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Two", "Three"]);
    let first = given.points[0].distance.expect("distance");
    assert!((first - distance).abs() < 1.0, "{first} {distance}");
    let seconds = given.points[0].seconds.expect("seconds");
    assert!((seconds - first / 5.0).abs() < 1e-6);
    assert!(given.points[0].local.is_some());

    // The speed is in the history from the next second on.
    let line = sentence('$', RMC);
    let doing = wait("a recorded speed", Duration::from_secs(5), || {
        peer.write_all(line.as_bytes()).expect("written");
        let doing = engine.course_arrivals(None).expect("estimates");
        matches!(
            doing.pace,
            Pace::UnderWay {
                average: Some(_),
                ..
            }
        )
        .then_some(doing)
    });
    let Pace::UnderWay {
        closing: Some(closing),
        average: Some(average),
    } = doing.pace
    else {
        panic!("{:?}", doing.pace);
    };
    assert!((average - SOG).abs() < 0.01, "{average}");
    let course = engine.read().course().cloned().expect("a course");
    let values = course.values.expect("values");
    assert_eq!(Some(closing), values.closing_speed);
    assert_eq!(doing.points[0].seconds, values.time_to_go);
    let later = doing.points[1].seconds.expect("seconds") - doing.points[0].seconds.expect("s");
    assert!((later - length(&points[1], &points[2]) / average).abs() < 1e-3);
}

#[test]
fn a_go_to_that_has_arrived_has_no_estimate() {
    let data = data("arrived");
    let (engine, _peer) = under_way(&data);
    let here = CoursePoint {
        position: at(48.117_3, 11.516_667),
        name: "Here".to_owned(),
    };
    engine.safety("deck").go_to(here).expect("going");
    let found = wait("an arrival", Duration::from_secs(5), || {
        engine.read().course().filter(|course| course.arrived)?;
        Some(engine.course_arrivals(Some(5.0)).expect("estimates"))
    });
    assert_eq!(found.points.len(), 1);
    assert!(found.points[0].distance.is_some());
    assert_eq!(found.pace, Pace::Given(5.0));
    assert_eq!(found.points[0].seconds, None);
    assert_eq!(found.points[0].at, None);
}

// Criterion 7: nothing that is not fresh is used.
#[test]
fn with_no_fresh_position_the_points_are_listed_with_no_distance_or_estimate() {
    let data = data("no-position");
    let (id, _) = route(&data);
    let (engine, _peer) = under_way(&data);
    engine
        .safety("deck")
        .follow(&id, false, 0)
        .expect("followed");
    drop(engine);
    std::fs::remove_dir_all(data.join("connections")).expect("removed");
    let engine = engine::start(&data).expect("it starts again");
    let found = engine.course_arrivals(Some(5.0)).expect("estimates");
    assert_eq!(found.points.len(), 3);
    assert!(
        found
            .points
            .iter()
            .all(|p| p.distance.is_none() && p.seconds.is_none() && p.at.is_none())
    );
}

#[test]
fn with_a_position_and_no_speed_there_is_a_distance_and_no_estimate() {
    let data = data("no-speed");
    let (id, _) = route(&data);
    let (server, address) = listener();
    connect(&data, "gps", &tcp(&address));
    let engine = engine::start(&data).expect("it starts");
    let mut peer = accept(&server);
    let line = sentence(
        '$',
        "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,",
    );
    let position = Key::own("navigation.position").expect("a path");
    wait("a position", Duration::from_secs(5), || {
        peer.write_all(line.as_bytes()).expect("written");
        engine.read().get(&position).map(|_| ())
    });
    engine
        .safety("deck")
        .follow(&id, false, 0)
        .expect("followed");
    let found = engine.course_arrivals(None).expect("estimates");
    assert!(
        found
            .points
            .iter()
            .all(|p| p.distance.is_some() && p.seconds.is_none())
    );
}

// SPEC-0349, criteria 1, 2 and 5.
#[test]
fn a_saved_route_says_where_the_boat_will_be() {
    let data = std::env::temp_dir().join(format!("places-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("made");
    let (id, points) = route(&data);
    let engine = engine::start(&data).expect("it starts");
    let departure = When::Utc(WINTER);
    let leg = length(&points[0], &points[1]);
    let half = WINTER + (leg / 5.0 * 500.0) as i64;
    let times = [When::Utc(WINTER - 1), When::Utc(half)];
    let found = engine
        .route_positions(&id, false, Some(&departure), 5.0, &times)
        .expect("positions");
    assert_eq!(found.pace, Pace::Given(5.0));
    assert_eq!(found.places[0].whereabouts, Whereabouts::BeforeDeparture);
    let Whereabouts::At {
        position, ahead, ..
    } = found.places[1].whereabouts
    else {
        panic!("{found:?}");
    };
    assert_eq!(ahead, 1);
    assert!(
        (position.latitude_degrees() - 48.25).abs() < 1e-3,
        "{position:?}"
    );
    let many = vec![When::Utc(WINTER); 10_001];
    assert_eq!(
        engine.route_positions(&id, false, Some(&departure), 5.0, &many),
        Err(ArrivalsRefused::TooMany)
    );
    assert_eq!(
        engine.route_positions(&id, false, Some(&departure), 500.0, &times),
        Err(ArrivalsRefused::Speed)
    );
    assert_eq!(
        engine.course_positions(&times, None),
        Err(ArrivalsRefused::NoCourse)
    );
}

// SPEC-0349, criteria 3 and 4.
#[test]
fn the_course_is_sailed_from_the_boat_now() {
    let data = data("places-course");
    let (id, _) = route(&data);
    let (engine, _peer) = under_way(&data);
    engine
        .safety("deck")
        .follow(&id, false, 1)
        .expect("followed");
    let now = engine.read().date().millis.expect("a date");
    let found = engine
        .course_positions(&[When::Utc(now + 60_000)], Some(5.0))
        .expect("positions");
    let Whereabouts::At {
        position,
        ahead,
        distance,
    } = found.places[0].whereabouts
    else {
        panic!("{found:?}");
    };
    // A minute at 5 m/s from where the boat is, give or take the seconds since the date was read.
    assert_eq!(ahead, 0);
    assert!((distance - 300.0).abs() < 20.0, "{distance}");
    let boat = at(48.1173, 11.516_667);
    assert!((rhumb_line::inverse(boat, position).distance.metres() - distance).abs() < 5.0);
}

// SPEC-0349, criterion 3: "now" is the boat where it is, not a boat yet to leave.
#[test]
fn asked_for_now_the_boat_is_where_it_is() {
    let data = data("places-now");
    let (id, _) = route(&data);
    let (engine, _peer) = under_way(&data);
    engine
        .safety("deck")
        .follow(&id, false, 1)
        .expect("followed");
    for _ in 0..20 {
        let found = engine
            .course_positions(&[When::Now, When::FromNow(-1)], Some(5.0))
            .expect("positions");
        let Whereabouts::At { distance, .. } = found.places[0].whereabouts else {
            panic!("{found:?}");
        };
        assert!(distance < 0.01, "{distance}");
        assert_eq!(found.places[1].whereabouts, Whereabouts::BeforeDeparture);
        std::thread::sleep(Duration::from_millis(7));
    }
    let left = engine
        .route_positions(&id, false, None, 5.0, &[When::Now])
        .expect("positions");
    assert!(matches!(left.places[0].whereabouts, Whereabouts::At { .. }));
}

// SPEC-0349, criterion 5: a time that names no instant, and a route that is not there.
#[test]
fn a_time_or_a_route_that_is_not_there_is_refused() {
    let data = data("places-refused");
    let (id, _) = route(&data);
    let engine = engine::start(&data).expect("it starts");
    assert!(matches!(
        engine.route_positions(&id, false, None, 5.0, &[When::Utc(i64::MAX)]),
        Err(ArrivalsRefused::Time(_))
    ));
    assert_eq!(
        engine.route_positions(
            &Id::parse("00000000000000000000000000000000").expect("an id"),
            false,
            None,
            5.0,
            &[]
        ),
        Err(ArrivalsRefused::UnknownRoute)
    );
    assert_eq!(
        engine.course_positions(&[], Some(5.0)),
        Err(ArrivalsRefused::NoCourse)
    );
}

// SPEC-0349, criterion 4: with no fresh position, nothing is said of where the boat will be.
#[test]
fn with_no_fresh_position_no_place_is_given() {
    let data = data("places-no-position");
    let (id, _) = route(&data);
    let (engine, peer) = under_way(&data);
    engine
        .safety("deck")
        .follow(&id, false, 1)
        .expect("followed");
    // The course is kept over a restart, the position is not.
    drop(engine);
    drop(peer);
    let engine = engine::start(&data).expect("it starts again");
    let found = engine
        .course_positions(&[When::FromNow(60_000)], Some(5.0))
        .expect("positions");
    assert_eq!(found.places[0].whereabouts, Whereabouts::Unknown);
}
