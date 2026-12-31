//! Tests for SPEC-0251, criteria 2 to 6: the engine as a device on the bus of a CAN interface, where
//! what it writes comes back as frames like any other.

use std::time::Duration;

use engine_api::{Condition, Monotonic};
use ingest::n2k::Frame;
use ingest::n2k::candump::write_line;
use ingest::n2k::claim::Identity;
use ingest::n2k::stream::GatewayFormat;
use ingest::output::{Outgoing, RelayKind};
use transport::{Event, Reason, State};

use crate::inputs::course_output::{CourseSentence, OUTPUT_STOPPED};
use crate::inputs::{Pipeline, Source};

fn line(p: &mut Pipeline, connection: u16, millis: u64, text: &str) {
    p.handle(&Event::Line {
        connection,
        at: Duration::from_millis(millis),
        sender: None,
        bytes: text.as_bytes().to_vec(),
    });
}

fn state(p: &mut Pipeline, millis: u64, state: State) {
    p.handle(&Event::State {
        connection: 1,
        at: Duration::from_millis(millis),
        state,
    });
}

/// A depth sounder on connection 0 and a CAN interface on connection 1.
fn pipeline() -> Pipeline {
    let mut p = Pipeline::new(&["depth".to_owned()]);
    let id = p.add(&Source {
        name: "bus".to_owned(),
        format: Some(GatewayFormat::Candump),
        can: true,
        ..Source::default()
    });
    assert_eq!(id, Some(1));
    p.set_identity(Identity {
        unique: 1,
        address: 100,
    });
    state(&mut p, 0, State::Connected);
    p
}

fn relaying() -> Pipeline {
    let mut p = pipeline();
    p.set_relay(&[(1, vec![RelayKind::Depth])], false).unwrap();
    p
}

/// The frames written at this time.
fn tick(p: &mut Pipeline, millis: u64) -> Vec<Frame> {
    p.tick(Monotonic::from_millis(millis));
    p.take_output()
        .into_iter()
        .flat_map(|ready| {
            assert_eq!(ready.connection, 1);
            let Outgoing::Frames(frames) = ready.outgoing else {
                panic!("frames");
            };
            frames.frames().to_vec()
        })
        .collect()
}

/// The frame as the interface gives it back.
fn read_back(p: &mut Pipeline, millis: u64, frame: &Frame) {
    let text = write_line(Duration::from_secs(1), "can0", frame).unwrap();
    line(p, 1, millis, &text);
}

fn echo(p: &mut Pipeline, millis: u64, frames: &[Frame]) {
    for frame in frames {
        read_back(p, millis, frame);
    }
}

fn groups(frames: &[Frame]) -> Vec<u32> {
    frames.iter().map(|f| f.id().pgn()).collect()
}

fn depth(p: &mut Pipeline, millis: u64) {
    let body = "SDDPT,4.2,0.5";
    let sum = ingest::nmea0183::checksum(body);
    line(p, 0, millis, &format!("${body}*{sum:02X}"));
}

fn cautioned(p: &Pipeline) -> bool {
    p.alerts()
        .load()
        .iter()
        .any(|alert| alert.identity.kind == OUTPUT_STOPPED && alert.condition == Condition::Active)
}

/// Joins, with every frame coming back.
fn join(p: &mut Pipeline) {
    for millis in [0, 1000, 2000] {
        let written = tick(p, millis);
        echo(p, millis, &written);
    }
}

/// SPEC-0251, criterion 2.
#[test]
fn nothing_is_written_to_a_can_interface_with_nothing_switched_on() {
    let mut p = pipeline();
    for second in 0..10 {
        depth(&mut p, second * 1000);
        assert!(tick(&mut p, second * 1000).is_empty());
    }
}

/// SPEC-0251, criterion 3.
#[test]
fn the_engine_joins_the_bus_and_then_writes_the_values() {
    let mut p = relaying();
    let first = tick(&mut p, 0);
    assert_eq!(groups(&first), [59_904]);
    echo(&mut p, 0, &first);
    let claim = tick(&mut p, 1000);
    assert_eq!(groups(&claim), [60_928]);
    echo(&mut p, 1000, &claim);
    assert!(tick(&mut p, 2000).is_empty());
    depth(&mut p, 2100);
    let values = tick(&mut p, 2100);
    assert_eq!(groups(&values), [128_267]);
    assert_eq!(values[0].id().source(), 100);
}

/// SPEC-0251, criterion 3.
#[test]
fn a_can_interface_takes_the_course_that_nmea2000_carries() {
    let mut p = pipeline();
    p.set_course_output(Some((1, vec![CourseSentence::Xte])))
        .unwrap();
    assert!(
        p.set_course_output(Some((1, vec![CourseSentence::Apb])))
            .is_err()
    );
    assert_eq!(groups(&tick(&mut p, 0)), [59_904]);
}

/// SPEC-0251, criterion 4.
#[test]
fn a_frame_that_comes_back_counts_as_sent() {
    let mut p = relaying();
    join(&mut p);
    depth(&mut p, 2100);
    let values = tick(&mut p, 2100);
    echo(&mut p, 2200, &values);
    tick(&mut p, 4200);
    assert!(!cautioned(&p));
    let snapshot = format!("{:?}", p.cell().load());
    assert!(!snapshot.contains("\"bus"), "{snapshot}");
}

/// SPEC-0251, criterion 4.
#[test]
fn a_frame_that_does_not_come_back_stops_the_output() {
    let mut p = relaying();
    join(&mut p);
    depth(&mut p, 2100);
    assert!(!tick(&mut p, 2100).is_empty());
    tick(&mut p, 4200);
    assert!(cautioned(&p));
    depth(&mut p, 4300);
    assert!(!groups(&tick(&mut p, 4300)).contains(&128_267));
}

/// SPEC-0251, criterion 5.
#[test]
fn a_frame_of_other_data_at_the_engines_address_is_not_its_own() {
    let mut p = relaying();
    join(&mut p);
    depth(&mut p, 2100);
    let values = tick(&mut p, 2100);
    let mut data = values[0].data().to_vec();
    *data.last_mut().unwrap() ^= 1;
    let other = Frame::new(values[0].id(), &data).unwrap();
    read_back(&mut p, 2200, &other);
    tick(&mut p, 4200);
    assert!(cautioned(&p));
}

/// SPEC-0251, criterion 6.
#[test]
fn an_interface_opened_again_is_joined_again_and_a_replay_writes_nothing() {
    let mut p = relaying();
    join(&mut p);
    state(&mut p, 3000, State::Disconnected(Reason::Closed));
    state(&mut p, 3000, State::Connected);
    depth(&mut p, 3000);
    assert_eq!(groups(&tick(&mut p, 3000)), [59_904]);
    p.set_replaying(true);
    depth(&mut p, 3100);
    assert!(tick(&mut p, 3100).is_empty());
}
