//! SPEC-0165 over real sockets, with an engine and a library that hold what the test puts there.

#![allow(clippy::expect_used, clippy::panic)]

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use engine_api::{
    ActiveCourse, Area, Basis, Connection, Context, CoursePoint, DateSource, Engine, EngineDate,
    FollowedRoute, Freshness, Group, Id, Key, Kind, Leg, LegMargins, LegMethod, LegSet, LegValues,
    LibraryError, LibraryRead, LimitSetting, LoggedPoint, Monotonic, Motion, NavigationStatus,
    Notice, Output, Path, Position, Quality, Reading, ReceivedCourse, Route, RoutePoint,
    SafetyMessage, Saved, SignalKKind, SignalKServer, Simplified, Simplify, Size, Snapshot,
    SourceId, SourceReading, StatementOrigin, Static, Summary, Target, TargetDetails, Times, Track,
    TrackSummary, Transition, TurnRate, Value, View, Voyage, Waypoint, Within,
};
use serde_json::{Value as Json, json};
use signalk::{Network, Options, Server};
use tungstenite::{Message, WebSocket};

const NOW: Monotonic = Monotonic::from_secs(100);
const ID: &str = "0123456789abcdef0123456789abcdef";
const UUID: &str = "01234567-89ab-cdef-0123-456789abcdef";

#[derive(Debug, Clone, Default)]
struct Boat {
    values: Vec<(&'static str, Reading)>,
    targets: Vec<Target>,
    course: Option<ActiveCourse>,
    /// A log is being read.
    replayed: bool,
}

impl Snapshot for Boat {
    fn sequence(&self) -> u64 {
        1
    }
    fn published_at(&self) -> Monotonic {
        NOW
    }
    fn keys(&self) -> Vec<Key> {
        self.values
            .iter()
            .map(|(path, _)| Key::own(path).expect("a path"))
            .collect()
    }
    fn get(&self, key: &Key, _: Monotonic) -> Option<Reading> {
        assert_eq!(key.context, Context::SelfVessel);
        self.values
            .iter()
            .find(|(path, _)| Path::new(path).as_ref() == Ok(&key.path))
            .map(|(_, reading)| reading.clone())
    }
    fn sources(&self, _: &Key, _: Monotonic) -> Vec<SourceReading> {
        Vec::new()
    }
    fn targets(&self) -> Box<dyn Iterator<Item = &Target> + '_> {
        Box::new(self.targets.iter())
    }
    fn target(&self, mmsi: u32) -> Option<&Target> {
        self.targets.iter().find(|target| target.mmsi == mmsi)
    }
    fn safety_messages(&self) -> Box<dyn Iterator<Item = &SafetyMessage> + '_> {
        Box::new(std::iter::empty())
    }
    fn received_courses(&self, _: Monotonic) -> Vec<ReceivedCourse> {
        Vec::new()
    }
    fn received_course(&self, _: Monotonic) -> Option<ReceivedCourse> {
        None
    }
}

#[derive(Debug, Default)]
struct Held(Mutex<Boat>);

impl Engine for Held {
    fn is_replay(&self) -> bool {
        false
    }
    fn read(&self) -> View {
        let boat = self.0.lock().expect("the boat").clone();
        let course = boat.course.clone();
        let replayed = boat.replayed;
        View::new(Arc::new(boat), NOW)
            .with_date(EngineDate {
                millis: Some(1_767_000_000_000),
                source: DateSource::ComputerChecked,
                computer_ahead: None,
            })
            .with_course(course)
            .with_replayed(replayed)
    }
    fn connections(&self) -> Vec<Connection> {
        Vec::new()
    }
    fn outputs(&self) -> Vec<Output> {
        Vec::new()
    }
    fn limits(&self) -> Vec<LimitSetting> {
        Vec::new()
    }
    fn notices(&self, _: u64) -> Vec<Notice> {
        Vec::new()
    }
    fn alert_transitions(&self, _: u64) -> Vec<Transition> {
        Vec::new()
    }
    fn is_finished(&self) -> bool {
        false
    }
    fn has_failed(&self) -> bool {
        false
    }
    fn signal_k(&self) -> Option<SignalKServer> {
        None
    }
}

fn place(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("a position")
}

struct Library;

fn route() -> Saved<Route> {
    let point = |latitude, name: &str| RoutePoint {
        extras: Default::default(),
        position: place(latitude, -4.0),
        name: name.to_owned(),
        waypoint: None,
        leg: Leg::default(),
        margins: None,
    };
    Saved {
        id: Id::parse(ID).expect("an id"),
        revision: 1,
        data: Route {
            profile: None,
            extras: Default::default(),
            name: "Home".to_owned(),
            note: "by the reef".to_owned(),
            points: vec![point(48.0, "A"), point(49.0, "B")],
        },
    }
}

impl LibraryRead for Library {
    // Signal K asks for no route with fewer points.
    fn simplified_route(&self, id: &Id, _: &Simplify) -> Result<Simplified, LibraryError> {
        Err(LibraryError::NotFound(id.clone()))
    }
    // Signal K asks for no area.
    fn within(&self, _: &Area) -> Result<Within, LibraryError> {
        Ok(Within::default())
    }
    fn track_lines(
        &self,
        id: &Id,
        _: &Area,
        _: f64,
    ) -> Result<Vec<Vec<LoggedPoint>>, LibraryError> {
        Err(LibraryError::NotFound(id.clone()))
    }
    fn tracks(&self) -> Result<Vec<TrackSummary>, LibraryError> {
        Ok(Vec::new())
    }
    fn track(&self, id: &Id) -> Result<Saved<Track>, LibraryError> {
        Err(LibraryError::NotFound(id.clone()))
    }
    fn waypoints(&self) -> Result<Vec<Saved<Waypoint>>, LibraryError> {
        Ok(vec![self.waypoint(&Id::parse(ID).expect("an id"))?])
    }
    fn routes(&self) -> Result<Vec<Summary>, LibraryError> {
        let route = route();
        Ok(vec![Summary {
            id: route.id,
            revision: 1,
            name: route.data.name,
            points: 2,
            length: 111_000.0,
        }])
    }
    fn waypoint(&self, id: &Id) -> Result<Saved<Waypoint>, LibraryError> {
        if id.as_str() != ID {
            return Err(LibraryError::NotFound(id.clone()));
        }
        Ok(Saved {
            id: id.clone(),
            revision: 1,
            data: Waypoint {
                extras: Default::default(),
                name: "Buoy".to_owned(),
                position: place(48.5, -4.5),
                note: String::new(),
            },
        })
    }
    fn route(&self, _: &Id) -> Result<Saved<Route>, LibraryError> {
        Ok(route())
    }
    fn export(&self, _: &[Id], _: Times<engine_api::When>) -> Result<String, LibraryError> {
        Ok(String::new())
    }
    fn export_rtz(&self, _: &Id) -> Result<String, LibraryError> {
        Ok(String::new())
    }
}

fn reading(value: Value, origin: StatementOrigin) -> Reading {
    Reading {
        value,
        source: SourceId::new("gps"),
        received: Monotonic::from_secs(99),
        age: Duration::from_secs(1),
        freshness: Freshness::Fresh,
        quality: Quality::Good,
        basis: Basis::Measured,
        valid: None,
        origin,
        observation: 1,
    }
}

fn group<T>(value: T) -> Group<T> {
    Group {
        value,
        source: SourceId::new("ais"),
        received: Monotonic::from_secs(99),
        quality: Quality::Good,
    }
}

fn station(mmsi: u32, kind: Kind, own: bool) -> Target {
    let mut motion = Motion::new(Duration::from_secs(60));
    motion.position = Some(place(47.0, -3.0));
    motion.speed = Some(5.0);
    Target {
        mmsi,
        kind,
        own,
        first_heard: Monotonic::from_secs(50),
        last_heard: Monotonic::from_secs(99),
        max_future: Duration::from_secs(1),
        motion: Some(group(motion)),
        last_position: None,
        details: Arc::new(TargetDetails {
            name: Some(group(Some("OTHER".into()))),
            data: Some(group(Static {
                call_sign: Some("ABC".into()),
                imo: Some(9_074_729),
                ..Static::default()
            })),
            voyage: None,
            aid: None,
            extents: Vec::new(),
        }),
        beacon: None,
    }
}

fn boat() -> Boat {
    let own = |value| reading(value, StatementOrigin::Input);
    let mut stale = own(Value::Number(1.0));
    stale.freshness = Freshness::Stale;
    let mut suspect = own(Value::Number(1.0));
    suspect.quality = Quality::Suspect;
    Boat {
        replayed: false,
        values: vec![
            (
                "navigation.position",
                own(Value::Position(place(48.0, -4.0))),
            ),
            ("navigation.speedOverGround", own(Value::Number(3.5))),
            ("environment.depth.belowKeel", stale),
            ("navigation.headingTrue", suspect),
            (
                "navigation.magneticVariation",
                reading(Value::Number(-0.01), StatementOrigin::Engine),
            ),
            (
                "environment.outside.temperature",
                reading(Value::Number(290.0), StatementOrigin::Plugin),
            ),
        ],
        targets: vec![
            station(211_000_001, Kind::ClassA, false),
            station(2_320_000, Kind::BaseStation, false),
            station(235_000_000, Kind::ClassB, true),
        ],
        course: Some(ActiveCourse {
            destination: CoursePoint {
                position: place(49.0, -4.0),
                name: "B".to_owned(),
            },
            leg_start: place(48.0, -4.0),
            method: LegMethod::Rhumb,
            margins: None,
            route: Some(FollowedRoute {
                id: Id::parse(ID).expect("an id"),
                name: "Home".to_owned(),
                revision: 1,
                reversed: false,
                activated: Some(1_766_996_400_000),
                index: 1,
                points: 2,
                differs: false,
            }),
            arrived: false,
            restored: false,
            values: Some(LegValues {
                distance: 1000.0,
                bearing: engine_api::Angle::from_radians(0.5),
                track: engine_api::Angle::from_radians(0.4),
                cross_track: -12.0,
                steer: None,
                closing_speed: Some(3.0),
                time_to_go: None,
                magnetic: None,
            }),
        }),
    }
}

fn everything() -> Options {
    Options {
        relay: [
            SignalKKind::Position,
            SignalKKind::CogSog,
            SignalKKind::Ais,
            SignalKKind::Other,
        ]
        .into_iter()
        .collect(),
        course: true,
        seed: "test".to_owned(),
        ..Options::default()
    }
}

struct Rig {
    server: Server,
    engine: Held,
    address: SocketAddr,
}

impl Rig {
    fn new(options: Options) -> Self {
        let server =
            Server::bind("127.0.0.1:0".parse().expect("an address"), options).expect("listening");
        let address = server.address().expect("an address");
        Self {
            server,
            engine: Held(Mutex::new(boat())),
            address,
        }
    }

    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect(self.address).expect("connected");
        stream.set_nonblocking(true).expect("nonblocking");
        stream
    }

    fn poll(&mut self) {
        self.server.poll(&self.engine, &Library);
        std::thread::sleep(Duration::from_millis(2));
    }

    /// Everything the server answers to `head`, until it closes.
    fn answer(&mut self, head: &[u8]) -> String {
        let mut stream = self.connect();
        stream.write_all(head).expect("sent");
        let mut answer = Vec::new();
        let started = Instant::now();
        'open: loop {
            self.poll();
            // All that has arrived, so that a large answer does not take a poll for each piece and
            // outlast the server's patience where a sleep is long.
            loop {
                let mut bytes = [0; 4096];
                match stream.read(&mut bytes) {
                    Ok(0) => break 'open,
                    Ok(count) => answer.extend_from_slice(&bytes[..count]),
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => break 'open,
                }
            }
            assert!(started.elapsed() < Duration::from_secs(10), "no close");
        }
        String::from_utf8(answer).expect("text")
    }

    fn get(&mut self, path: &str) -> (u16, Json) {
        let head = format!("GET {path} HTTP/1.1\r\nHost: {}\r\n\r\n", self.address);
        let answer = self.answer(head.as_bytes());
        let status = answer.split(' ').nth(1).expect("a status");
        let body = answer.split_once("\r\n\r\n").expect("a body").1;
        (
            status.parse().expect("a number"),
            serde_json::from_str(body).expect("JSON"),
        )
    }

    fn stream(&mut self, query: &str) -> WebSocket<TcpStream> {
        let stream = TcpStream::connect(self.address).expect("connected");
        // Not a read timeout: Windows reports one as a failure, and leaves the socket unusable.
        stream.set_nonblocking(true).expect("nonblocking");
        let url = format!("ws://{}/signalk/v1/stream{query}", self.address);
        let mut handshake = tungstenite::client(url, stream);
        loop {
            self.poll();
            match handshake {
                Ok((socket, _)) => return socket,
                Err(tungstenite::HandshakeError::Interrupted(mid)) => handshake = mid.handshake(),
                Err(tungstenite::HandshakeError::Failure(error)) => panic!("{error}"),
            }
        }
    }

    /// The messages that arrive in the next `time`.
    fn messages(&mut self, socket: &mut WebSocket<TcpStream>, time: Duration) -> Vec<Json> {
        let mut messages = Vec::new();
        let started = Instant::now();
        while started.elapsed() < time {
            self.poll();
            if let Ok(Message::Text(text)) = socket.read() {
                messages.push(serde_json::from_str(&text).expect("JSON"));
            }
        }
        messages
    }
}

/// The value of a path of the own vessel or of another in the deltas; `None` if it is not there.
fn value<'a>(messages: &'a [Json], context: &str, path: &str) -> Option<&'a Json> {
    messages
        .iter()
        .filter(|delta| {
            delta["context"]
                .as_str()
                .is_some_and(|held| held.starts_with(context))
        })
        .flat_map(|delta| delta["updates"].as_array().into_iter().flatten())
        .flat_map(|update| update["values"].as_array().into_iter().flatten())
        .rfind(|value| value["path"] == path)
        .map(|value| &value["value"])
}

const SELF: &str = "vessels.urn:mrn:signalk:";
const SHIP: &str = "vessels.urn:mrn:imo:mmsi:211000001";

#[test]
fn discovery_names_where_the_rest_is() {
    let mut rig = Rig::new(everything());
    let (status, body) = rig.get("/signalk");
    assert_eq!(status, 200);
    let host = rig.address;
    assert_eq!(
        body["endpoints"]["v1"]["signalk-ws"],
        format!("ws://{host}/signalk/v1/stream")
    );
    assert_eq!(
        body["endpoints"]["v2"]["signalk-http"],
        format!("http://{host}/signalk/v2/api/")
    );
}

#[test]
fn the_document_holds_what_may_be_served_and_nothing_else() {
    let mut rig = Rig::new(everything());
    let (status, body) = rig.get("/signalk/v1/api/vessels/self");
    assert_eq!(status, 200);
    assert_eq!(body["navigation"]["position"]["value"]["latitude"], 48.0);
    assert_eq!(body["navigation"]["position"]["$source"], "gps");
    assert!(body["navigation"]["position"]["timestamp"].is_string());
    assert_eq!(body["navigation"]["speedOverGround"]["value"], 3.5);
    assert_eq!(body["navigation"]["magneticVariation"]["value"], -0.01);
    // Stale, suspect, and said by a plugin.
    assert!(body.get("environment").is_none());
    assert!(body["navigation"].get("headingTrue").is_none());
    let (_, all) = rig.get("/signalk/v1/api/");
    assert_eq!(
        all["vessels"]["urn:mrn:imo:mmsi:211000001"]["name"],
        "OTHER"
    );
    assert_eq!(
        all["vessels"]["urn:mrn:imo:mmsi:211000001"]["mmsi"],
        "211000001"
    );
    assert_eq!(
        all["vessels"]["urn:mrn:imo:mmsi:211000001"]["registrations"]["imo"]["value"],
        "IMO 9074729"
    );
    assert!(all["shore"]["basestations"]["urn:mrn:imo:mmsi:002320000"].is_object());
    assert!(all["vessels"].get("urn:mrn:imo:mmsi:235000000").is_none());
    assert_eq!(rig.get("/signalk/v1/api/nothing").0, 404);
}

#[test]
fn a_time_offset_is_served_as_signal_k_writes_it() {
    for (seconds, hhmm) in [
        (10_800.0, 300),
        (-12_600.0, -330),
        (19_800.0, 530),
        (0.0, 0),
    ] {
        let mut rig = Rig::new(everything());
        rig.engine.0.lock().expect("the boat").values.push((
            "environment.time.timezoneOffset",
            reading(Value::Number(seconds), StatementOrigin::Input),
        ));
        let (status, body) = rig.get("/signalk/v1/api/vessels/self");
        assert_eq!(status, 200);
        let served = &body["environment"]["time"]["timezoneOffset"]["value"];
        assert_eq!(served.as_f64(), Some(f64::from(hhmm)), "{seconds}");
    }
}

#[test]
fn without_a_kind_only_what_the_engine_computed_is_served() {
    let mut rig = Rig::new(Options::default());
    let (_, body) = rig.get("/signalk/v1/api/");
    let text = body.to_string();
    assert!(text.contains("magneticVariation"));
    assert!(!text.contains("position") && !text.contains("speedOverGround"));
    assert!(!text.contains("211000001"));
    assert_eq!(
        rig.get("/signalk/v2/api/vessels/self/navigation/course").0,
        404
    );
}

#[test]
fn the_stream_says_hello_and_sends_each_report_once() {
    let mut rig = Rig::new(everything());
    let mut socket = rig.stream("");
    let messages = rig.messages(&mut socket, Duration::from_millis(1500));
    let hello = &messages[0];
    assert!(hello["self"].as_str().expect("self").starts_with(SELF));
    assert_eq!(hello["version"], "1.7.0");
    assert_eq!(
        value(&messages, SELF, "navigation.speedOverGround"),
        Some(&json!(3.5))
    );
    assert!(value(&messages, SHIP, "navigation.position").is_none());
    assert!(
        rig.messages(&mut socket, Duration::from_millis(400))
            .is_empty()
    );

    // Its sensor falls silent.
    for (_, reading) in &mut rig.engine.0.lock().expect("the boat").values {
        reading.freshness = Freshness::Stale;
    }
    let messages = rig.messages(&mut socket, Duration::from_millis(600));
    assert_eq!(
        value(&messages, SELF, "navigation.speedOverGround"),
        Some(&Json::Null)
    );
}

// SPEC-0165, criteria 8 and 9: when a log starts to be read, a client is told that what it was
// sent is gone: the boat's own values, what the engine worked out and the course.
#[test]
fn nothing_of_a_played_log_is_served() {
    let mut rig = Rig::new(everything());
    let mut socket = rig.stream("");
    let messages = rig.messages(&mut socket, Duration::from_millis(1500));
    assert!(value(&messages, SELF, "navigation.speedOverGround").is_some());

    rig.engine.0.lock().expect("the boat").replayed = true;
    let messages = rig.messages(&mut socket, Duration::from_millis(600));
    for path in [
        "navigation.speedOverGround",
        "navigation.magneticVariation",
        "navigation.course.calcValues.distance",
    ] {
        assert_eq!(value(&messages, SELF, path), Some(&Json::Null), "{path}");
    }
    let (_, course) = rig.get("/signalk/v2/api/vessels/self/navigation/course");
    assert!(
        course["nextPoint"].is_null() && course["calcValues"].is_null(),
        "{course}"
    );
    let (_, document) = rig.get("/signalk/v1/api/vessels/self");
    assert!(document["navigation"].is_null(), "{document}");
}

#[test]
fn every_station_is_sent_to_who_asks_for_all() {
    let mut rig = Rig::new(everything());
    let mut socket = rig.stream("?subscribe=all");
    let messages = rig.messages(&mut socket, Duration::from_millis(600));
    assert_eq!(
        value(&messages, SHIP, "navigation.speedOverGround"),
        Some(&json!(5.0))
    );
    assert_eq!(
        value(&messages, SHIP, "communication.callsignVhf"),
        Some(&json!("ABC"))
    );
    assert!(value(&messages, "vessels.urn:mrn:imo:mmsi:235000000", "").is_none());
}

#[test]
fn the_course_is_served_and_its_values_end() {
    let mut rig = Rig::new(everything());
    let (status, course) = rig.get("/signalk/v2/api/vessels/self/navigation/course");
    assert_eq!(status, 200);
    assert_eq!(
        course["activeRoute"]["href"],
        format!("/resources/routes/{UUID}")
    );
    assert_eq!(course["nextPoint"]["position"]["latitude"], 49.0);
    assert_eq!(course["previousPoint"]["position"]["latitude"], 48.0);
    assert_eq!(course["startTime"], "2025-12-29T08:20:00.000Z");
    assert_eq!(course["calcValues"]["crossTrackError"], -12.0);
    assert!(course["calcValues"].get("timeToGo").is_none());

    let mut socket = rig.stream("");
    let messages = rig.messages(&mut socket, Duration::from_millis(400));
    let path = "navigation.course.calcValues.distance";
    assert_eq!(value(&messages, SELF, path), Some(&json!(1000.0)));
    if let Some(course) = &mut rig.engine.0.lock().expect("the boat").course {
        course.values = None;
    }
    let messages = rig.messages(&mut socket, Duration::from_millis(1500));
    assert_eq!(value(&messages, SELF, path), Some(&Json::Null));
}

// SPEC-0203, criterion 10: a client that steers is told no course along a tight leg.
#[test]
fn a_course_along_close_quarters_or_below_a_minimum_is_not_served() {
    for (set, served) in [
        (LegSet::Passage, true),
        (LegSet::CloseQuarters, false),
        (LegSet::BelowMinimum, false),
    ] {
        let mut rig = Rig::new(everything());
        if let Some(course) = &mut rig.engine.0.lock().expect("the boat").course {
            course.margins = Some(LegMargins {
                set,
                warnings: Vec::new(),
            });
        }
        let (_, course) = rig.get("/signalk/v2/api/vessels/self/navigation/course");
        assert_eq!(
            course.get("nextPoint").is_some(),
            served,
            "{set:?}: {course}"
        );
        assert_eq!(
            course.get("calcValues").is_some(),
            served,
            "{set:?}: {course}"
        );
    }
}

#[test]
fn routes_and_waypoints_are_resources() {
    let mut rig = Rig::new(Options::default());
    let (status, routes) = rig.get("/signalk/v2/api/resources/routes");
    assert_eq!(status, 200);
    let route = &routes[UUID];
    assert_eq!(route["name"], "Home");
    assert_eq!(route["distance"], 111_000.0);
    assert_eq!(
        route["feature"]["geometry"]["coordinates"],
        json!([[-4.0, 48.0], [-4.0, 49.0]])
    );
    let (_, one) = rig.get(&format!("/signalk/v2/api/resources/routes/{UUID}"));
    assert_eq!(&one, route);
    let (_, waypoint) = rig.get(&format!("/signalk/v2/api/resources/waypoints/{UUID}"));
    assert_eq!(
        waypoint["feature"]["geometry"]["coordinates"],
        json!([-4.5, 48.5])
    );
    let other = "/signalk/v2/api/resources/waypoints/ffffffffffffffffffffffffffffffff";
    assert_eq!(rig.get(other).0, 404);
    assert_eq!(rig.get("/signalk/v2/api/resources/notes").0, 404);
}

#[test]
fn nothing_can_be_changed_and_strangers_are_refused() {
    let mut rig = Rig::new(everything());
    let host = rig.address;
    let put = format!("PUT /signalk/v1/api/ HTTP/1.1\r\nHost: {host}\r\n\r\n");
    assert!(rig.answer(put.as_bytes()).starts_with("HTTP/1.1 405"));
    let foreign =
        format!("GET /signalk HTTP/1.1\r\nHost: {host}\r\nOrigin: http://evil.example\r\n\r\n");
    assert!(rig.answer(foreign.as_bytes()).starts_with("HTTP/1.1 403"));
}

#[test]
fn what_is_too_long_or_no_request_is_closed_and_the_server_goes_on() {
    let mut rig = Rig::new(everything());
    let long = format!("GET /{} HTTP/1.1\r\n", "a".repeat(9000));
    assert_eq!(rig.answer(long.as_bytes()), "");
    assert_eq!(rig.answer(b"\0\x01\x02\r\n\r\n"), "");
    let mut socket = rig.stream("");
    socket
        .send(Message::text("x".repeat(17 * 1024)))
        .expect("sent");
    let started = Instant::now();
    loop {
        rig.poll();
        match socket.read() {
            Ok(Message::Close(_)) => break,
            Err(tungstenite::Error::Io(error)) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(tungstenite::Error::Io(error)) if error.kind() == io::ErrorKind::TimedOut => {}
            Err(_) => break,
            Ok(_) => {}
        }
        assert!(started.elapsed() < Duration::from_secs(10), "no close");
    }
    assert_eq!(rig.get("/signalk").0, 200);
}

#[test]
fn no_more_than_sixteen_connections_are_held() {
    let mut rig = Rig::new(Options {
        allow: Network::parse("10.0.0.0/8").into_iter().collect(),
        ..Options::default()
    });
    let held: Vec<_> = (0..16).map(|_| rig.stream("")).collect();
    let head = format!("GET /signalk HTTP/1.1\r\nHost: {}\r\n\r\n", rig.address);
    assert_eq!(rig.answer(head.as_bytes()), "");
    drop(held);
    for _ in 0..50 {
        rig.poll();
    }
    assert_eq!(rig.get("/signalk").0, 200);
}

#[test]
fn all_that_a_station_reports_is_served() {
    let mut rig = Rig::new(everything());
    {
        let mut boat = rig.engine.0.lock().expect("the boat");
        let mut full = station(211_000_002, Kind::ClassA, false);
        let motion = full.motion.as_mut().expect("motion");
        motion.value.course = Some(engine_api::Angle::from_radians(1.0));
        motion.value.heading = Some(engine_api::Angle::from_radians(1.5));
        motion.value.turn_rate = Some(TurnRate::Rate(0.1));
        motion.value.altitude = Some(30.0);
        motion.value.status = Some(NavigationStatus::Moored);
        let details = Arc::make_mut(&mut full.details);
        details.data = Some(group(Static {
            ship_type: Some(36),
            size: Some(Size::Dimensions {
                to_bow: 10,
                to_stern: 4,
                to_port: 5,
                to_starboard: 2,
            }),
            ..Static::default()
        }));
        details.voyage = Some(group(Voyage {
            destination: Some("BREST".into()),
            arrival: engine_api::Arrival {
                month: None,
                day: None,
                hour: None,
                minute: None,
            },
            draught: Some(2.5),
        }));
        let mut partial = station(211_000_003, Kind::Aircraft, false);
        Arc::make_mut(&mut partial.details).data = Some(group(Static {
            size: Some(Size::Dimensions {
                to_bow: 0,
                to_stern: 4,
                to_port: 0,
                to_starboard: 2,
            }),
            ..Static::default()
        }));
        boat.targets = vec![
            full,
            partial,
            station(992_000_001, Kind::AidToNavigation, false),
        ];
    }
    let (_, all) = rig.get("/signalk/v1/api/");
    let ship = &all["vessels"]["urn:mrn:imo:mmsi:211000002"];
    let value = |path: &str| path.split('.').fold(ship, |node, name| &node[name])["value"].clone();
    for (path, expected) in [
        ("navigation.courseOverGroundTrue", json!(1.0)),
        ("navigation.headingTrue", json!(1.5)),
        ("navigation.rateOfTurn", json!(0.1)),
        ("navigation.state", json!("moored")),
        ("design.aisShipType", json!({ "id": 36 })),
        ("design.length", json!({ "overall": 14 })),
        ("design.beam", json!(7)),
        ("design.draft", json!({ "current": 2.5 })),
        ("sensors.ais.fromBow", json!(10)),
        ("sensors.ais.fromCenter", json!(1.5)),
        ("navigation.destination.commonName", json!("BREST")),
    ] {
        assert_eq!(value(path), expected, "{path}");
    }
    assert_eq!(value("navigation.position")["altitude"], 30.0);
    let partial = &all["aircraft"]["urn:mrn:imo:mmsi:211000003"];
    assert!(partial["mmsi"].is_string());
    assert!(partial.get("design").is_none() && partial.get("sensors").is_none());
    assert!(all["atons"]["urn:mrn:imo:mmsi:992000001"].is_object());
}

#[test]
fn the_values_of_the_course_and_all_waypoints_have_their_own_requests() {
    let mut rig = Rig::new(everything());
    let (status, values) = rig.get("/signalk/v2/api/vessels/self/navigation/course/calcValues");
    assert_eq!(status, 200);
    assert_eq!(values["distance"], 1000.0);
    let (_, waypoints) = rig.get("/signalk/v2/api/resources/waypoints");
    assert_eq!(waypoints[UUID]["name"], "Buoy");
}

#[test]
fn a_value_of_the_course_that_changes_is_sent_again() {
    let mut rig = Rig::new(everything());
    let mut socket = rig.stream("");
    rig.messages(&mut socket, Duration::from_millis(400));
    if let Some(course) = &mut rig.engine.0.lock().expect("the boat").course
        && let Some(values) = &mut course.values
    {
        values.distance = 1001.0;
    }
    let messages = rig.messages(&mut socket, Duration::from_millis(1500));
    let path = "navigation.course.calcValues.distance";
    assert_eq!(value(&messages, SELF, path), Some(&json!(1001.0)));
}

#[test]
fn a_request_that_comes_in_pieces_is_waited_for_and_then_given_up() {
    let mut rig = Rig::new(everything());
    let mut stream = rig.connect();
    stream
        .write_all(b"GET /signalk HTTP/1.1\r\n")
        .expect("sent");
    for _ in 0..50 {
        rig.poll();
    }
    write!(stream, "Host: {}\r\n\r\n", rig.address).expect("sent");
    let mut answer = Vec::new();
    let started = Instant::now();
    loop {
        rig.poll();
        let mut bytes = [0; 4096];
        match stream.read(&mut bytes) {
            Ok(0) => break,
            Ok(count) => answer.extend_from_slice(&bytes[..count]),
            Err(_) => {}
        }
        assert!(started.elapsed() < Duration::from_secs(10), "no close");
    }
    assert!(answer.starts_with(b"HTTP/1.1 200"));

    let started = Instant::now();
    assert_eq!(rig.answer(b"GET /signalk HTTP/1.1\r\n"), "");
    assert!(started.elapsed() >= Duration::from_secs(5));
}

#[test]
fn a_head_and_a_message_within_their_limits_are_taken() {
    let mut rig = Rig::new(everything());
    let head = |padding: usize| {
        format!(
            "GET /signalk HTTP/1.1\r\nHost: {}\r\nX: {}\r\n\r\n",
            rig.address,
            "a".repeat(padding)
        )
    };
    let (within, over) = (head(8000), head(8200));
    assert!(rig.answer(within.as_bytes()).starts_with("HTTP/1.1 200"));
    assert_eq!(rig.answer(over.as_bytes()), "");

    let mut socket = rig.stream("?subscribe=none");
    let long = format!(
        r#"{{"requestId":"long","padding":"{}"}}"#,
        "a".repeat(15 * 1024)
    );
    socket.send(Message::text(long)).expect("sent");
    let messages = rig.messages(&mut socket, Duration::from_millis(500));
    assert!(
        messages
            .iter()
            .any(|message| message["requestId"] == "long")
    );
}

#[test]
fn an_answer_too_large_for_one_write_arrives_whole() {
    let mut rig = Rig::new(everything());
    rig.engine.0.lock().expect("the boat").targets = (0..20_000)
        .map(|n| station(300_000_000 + n, Kind::ClassB, false))
        .collect();
    let (status, all) = rig.get("/signalk/v1/api/");
    assert_eq!(status, 200);
    assert_eq!(
        all["vessels"].as_object().map(serde_json::Map::len),
        Some(20_001)
    );
}
