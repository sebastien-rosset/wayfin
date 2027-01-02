//! Tests for SPEC-0252, criteria 2 to 8: an engine's J1939 values on their own bus, passed to the
//! boat's NMEA 2000 network.

use std::time::Duration;

use engine_api::{Condition, Monotonic};
use ingest::n2k::Message;
use ingest::n2k::stream::GatewayFormat;
use ingest::output::{Outgoing, RelayKind};
use transport::Event;

use crate::inputs::relay::RELAY_STOPPED;
use crate::inputs::{Pipeline, Source};

/// Engine speed 1600 rpm, PGN 61444.
const SPEED: &str = "0CF00400#FFFFFF0032FFFFFF";
/// Coolant temperature 90 degrees C, PGN 65262.
const COOLANT: &str = "18FEEE00#82FFFFFFFFFFFFFF";

fn line(p: &mut Pipeline, connection: u16, millis: u64, text: &str) {
    p.handle(&Event::Line {
        connection,
        at: Duration::from_millis(millis),
        sender: None,
        bytes: text.as_bytes().to_vec(),
    });
}

fn can(p: &mut Pipeline, connection: u16, millis: u64, frame: &str) {
    line(
        p,
        connection,
        millis,
        &format!("(0000000001.000000) can1 {frame}"),
    );
}

/// The engine's bus on connection 0, a gateway to the boat's network on 1, and on 2 the same kind
/// of bus that nobody has said to be an engine's.
fn pipeline() -> Pipeline {
    let mut p = Pipeline::with_formats(&[], &[]);
    for (name, engine_bus) in [("eng", true), ("bus", false), ("other", false)] {
        p.add(&Source {
            name: name.to_owned(),
            format: Some(if name == "bus" {
                GatewayFormat::ActisenseBinary
            } else {
                GatewayFormat::Candump
            }),
            can: name != "bus",
            engine_bus,
            ..Source::default()
        });
    }
    p.set_relay(&[(1, vec![RelayKind::Engine])], false).unwrap();
    p
}

/// The messages written to the boat's network at this time.
fn tick(p: &mut Pipeline, millis: u64) -> Vec<Message> {
    p.tick(Monotonic::from_millis(millis));
    p.take_output()
        .into_iter()
        .map(|ready| {
            assert_eq!(ready.connection, 1);
            let Outgoing::Message(message) = ready.outgoing else {
                panic!("a message");
            };
            Message {
                pgn: message.pgn(),
                priority: message.priority(),
                source: 0,
                destination: None,
                time: None,
                data: message.data().to_vec(),
            }
        })
        .collect()
}

fn groups(messages: &[Message]) -> Vec<u32> {
    messages.iter().map(|m| m.pgn).collect()
}

fn cautioned(p: &Pipeline) -> bool {
    p.alerts()
        .load()
        .iter()
        .any(|alert| alert.identity.kind == RELAY_STOPPED && alert.condition == Condition::Active)
}

/// SPEC-0252, criterion 2.
#[test]
fn a_new_engine_speed_is_written_once() {
    let mut p = pipeline();
    can(&mut p, 0, 100, SPEED);
    let said = tick(&mut p, 100);
    assert_eq!(groups(&said), [127_488]);
    // Instance 0, 1600 rpm in quarters, boost not available.
    assert_eq!(said[0].data[..5], [0, 0x00, 0x19, 0xFF, 0xFF]);
    assert!(tick(&mut p, 600).is_empty());
}

/// SPEC-0252, criterion 3.
#[test]
fn temperatures_are_written_with_no_warning_raised() {
    let mut p = pipeline();
    can(&mut p, 0, 100, COOLANT);
    let said = tick(&mut p, 100);
    assert_eq!(groups(&said), [127_489]);
    let data = &said[0].data;
    assert_eq!(data.len(), 26);
    // Oil pressure not available, 363.15 K in hundredths, both status fields clear.
    assert_eq!(data[1..3], [0xFF, 0xFF]);
    assert_eq!(data[5..7], 36_315_u16.to_le_bytes());
    assert_eq!(data[20..24], [0, 0, 0, 0]);
}

/// SPEC-0252, criterion 4.
#[test]
fn nothing_is_written_from_a_bus_that_is_not_an_engines() {
    let mut p = pipeline();
    can(&mut p, 2, 100, SPEED);
    can(&mut p, 2, 100, COOLANT);
    assert!(tick(&mut p, 100).is_empty());
}

/// SPEC-0252, criterion 5.
#[test]
fn an_engine_that_the_boats_network_already_has_is_left_alone() {
    let mut p = pipeline();
    // A 127488 of engine 0 from a gateway on another connection.
    can(&mut p, 2, 100, "09F20023#00E803FFFFFFFFFF");
    p.tick(Monotonic::from_millis(100));
    can(&mut p, 0, 200, SPEED);
    assert!(tick(&mut p, 200).is_empty());
}

/// SPEC-0252, criteria 6 and 7.
#[test]
fn a_silent_engine_is_not_written_and_raises_no_caution() {
    let mut p = pipeline();
    can(&mut p, 0, 100, COOLANT);
    assert_eq!(tick(&mut p, 100).len(), 1);
    for second in 1..30 {
        assert!(tick(&mut p, second * 1000).is_empty());
    }
    assert!(!cautioned(&p));
    // The speed that is heard now does not bring the old temperature along.
    can(&mut p, 0, 30_000, SPEED);
    assert_eq!(groups(&tick(&mut p, 30_000)), [127_488]);
}

/// SPEC-0252, criterion 8.
#[test]
fn a_replay_writes_nothing() {
    let mut p = pipeline();
    p.set_replaying(true);
    can(&mut p, 0, 100, SPEED);
    assert!(tick(&mut p, 100).is_empty());
}

/// SPEC-0252, criterion 3: what the engine's computer works out itself is written too.
#[test]
fn load_and_fuel_rate_are_written() {
    let mut p = pipeline();
    // PGN 61443, 40 percent load; PGN 65266, 10 litres an hour.
    can(&mut p, 0, 100, "0CF00300#FFFF28FFFFFFFFFF");
    can(&mut p, 0, 100, "18FEF200#C800FFFFFFFFFFFF");
    let said = tick(&mut p, 100);
    assert_eq!(groups(&said), [127_489]);
    let data = &said[0].data;
    assert_eq!(data[9..11], 100_u16.to_le_bytes());
    assert_eq!(data[24], 40);
}

/// SPEC-0252, criterion 6.
#[test]
fn a_value_that_went_stale_is_not_available_in_the_next_message() {
    let mut p = pipeline();
    can(&mut p, 0, 100, COOLANT);
    tick(&mut p, 100);
    // Time goes on, as it does in the app: the store refuses what is far ahead of its clock.
    tick(&mut p, 10_000);
    // PGN 65271, alternator 14.0 V, long after the coolant temperature was last heard.
    can(&mut p, 0, 20_000, "18FEF700#FFFF1801FFFFFFFF");
    let said = tick(&mut p, 20_000);
    assert_eq!(groups(&said), [127_489]);
    assert_eq!(said[0].data[5..7], [0xFF, 0xFF]);
    assert_eq!(said[0].data[7..9], 1400_i16.to_le_bytes());
}

/// SPEC-0252, criterion 4: what was written is not taken for an engine gateway when it is heard.
#[test]
fn the_engines_own_message_heard_again_stops_nothing() {
    let mut p = pipeline();
    can(&mut p, 0, 100, SPEED);
    let said = tick(&mut p, 100);
    let data: String = said[0].data.iter().map(|b| format!("{b:02X}")).collect();
    can(&mut p, 2, 200, &format!("09F20023#{data}"));
    tick(&mut p, 200);
    can(&mut p, 0, 300, SPEED);
    assert_eq!(groups(&tick(&mut p, 300)), [127_488]);
}

/// SPEC-0252, criterion 7.
#[test]
fn a_write_that_fails_is_said() {
    let mut p = pipeline();
    can(&mut p, 0, 100, SPEED);
    tick(&mut p, 100);
    p.relay_unsent(1, Monotonic::from_millis(200));
    tick(&mut p, 300);
    assert!(cautioned(&p));
}

/// SPEC-0252, criterion 4: the slower message heard again stops nothing either, whatever it
/// rounded the values to.
#[test]
fn the_engines_slower_message_heard_again_stops_nothing() {
    let mut p = pipeline();
    // Coolant 90 degrees C and oil temperature; oil, coolant and fuel pressure; hours run; load;
    // fuel rate; alternator voltage.
    for frame in [
        "18FEEE00#82FF213EFFFFFFFF",
        "18FEEF00#33FFFF64FFFF21FF",
        "18FEE500#21030000FFFFFFFF",
        "0CF00300#FFFF28FFFFFFFFFF",
        "18FEF200#C900FFFFFFFFFFFF",
        "18FEF700#FFFF1901FFFFFFFF",
    ] {
        can(&mut p, 0, 100, frame);
    }
    let said = tick(&mut p, 100);
    assert_eq!(groups(&said), [127_489]);
    // Heard again from the network, in the frames of a fast packet of PGN 127489.
    let data = &said[0].data;
    let (first, rest) = data.split_at(6);
    let mut frames = vec![[&[0, data.len() as u8][..], first].concat()];
    for (n, part) in rest.chunks(7).enumerate() {
        frames.push([&[n as u8 + 1][..], part].concat());
    }
    for bytes in frames {
        let hex: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
        can(&mut p, 2, 200, &format!("09F20123#{hex}"));
    }
    tick(&mut p, 200);
    can(&mut p, 0, 700, "18FEEE00#83FFFFFFFFFFFFFF");
    assert_eq!(groups(&tick(&mut p, 700)), [127_489]);
}

/// SPEC-0252, criterion 5: once the network's own engine gateway has gone quiet, the values of the
/// engine's bus are passed on.
#[test]
fn an_engine_gateway_that_went_quiet_no_longer_counts() {
    let mut p = pipeline();
    can(&mut p, 2, 100, "09F20023#00E803FFFFFFFFFF");
    p.tick(Monotonic::from_millis(100));
    tick(&mut p, 10_000);
    can(&mut p, 0, 20_000, SPEED);
    assert_eq!(groups(&tick(&mut p, 20_000)), [127_488]);
}

/// Current gear forward and transmission oil, PGN 61445 and 65272 from address 3.
const GEAR: &str = "18F00503#7DFFFF7EFFFFFFFF";
/// A coolant temperature far too high, SPN 110 FMI 0, with the red stop lamp on.
const OVERHEAT: &str = "18FECA00#10FF6E000001FFFF";

/// SPEC-0252, criterion 10.
#[test]
fn the_gear_is_written_as_127493() {
    let mut p = pipeline();
    can(&mut p, 0, 100, GEAR);
    let said = tick(&mut p, 100);
    assert_eq!(groups(&said), [127_493]);
    // Instance 0, forward, no warning.
    assert_eq!(said[0].data[0], 0);
    assert_eq!(said[0].data[1] & 0x03, 0);
    assert_eq!(said[0].data[6], 0);
    // Heard again from the boat's network, it is not taken for another gearbox.
    can(&mut p, 0, 700, GEAR);
    assert_eq!(groups(&tick(&mut p, 700)), [127_493]);
}

/// SPEC-0252, criterion 9.
#[test]
fn a_fault_raises_its_bits_in_127489_and_ends_with_the_list() {
    let mut p = pipeline();
    can(&mut p, 0, 100, OVERHEAT);
    can(&mut p, 0, 200, COOLANT);
    let said = tick(&mut p, 200);
    assert_eq!(groups(&said), [127_489]);
    // Check engine and over temperature.
    assert_eq!(said[0].data[20..22], [0b11, 0]);
    // The list is not repeated: after 5 s it says nothing.
    can(&mut p, 0, 6000, COOLANT);
    let said = tick(&mut p, 6000);
    assert_eq!(said[0].data[20..22], [0, 0]);
}

/// Oil pressure too low, SPN 100 FMI 1.
const OIL: &str = "18FECA00#10FF64000101FFFF";

/// SPEC-0252, criterion 9: a device's next list replaces its last one.
#[test]
fn a_new_list_of_faults_replaces_the_last() {
    let mut p = pipeline();
    can(&mut p, 0, 100, OVERHEAT);
    can(&mut p, 0, 200, OIL);
    can(&mut p, 0, 300, COOLANT);
    let said = tick(&mut p, 300);
    // Check engine and low oil pressure, and no longer over temperature.
    assert_eq!(said[0].data[20..22], [0b101, 0]);
}

/// SPEC-0252, criterion 9: the list of another device drops nothing of the engine's.
#[test]
fn the_faults_of_another_device_leave_the_engines_standing() {
    let mut p = pipeline();
    can(&mut p, 0, 100, OVERHEAT);
    // The transmission's own, SPN 177 FMI 0, from address 3.
    can(&mut p, 0, 200, "18FECA03#10FFB1000001FFFF");
    can(&mut p, 0, 300, COOLANT);
    let said = tick(&mut p, 300);
    assert_eq!(said[0].data[20..22], [0b11, 0]);
}

/// SPEC-0252, criterion 10: neutral and reverse as NMEA 2000 numbers them.
#[test]
fn neutral_and_reverse_are_written() {
    for (frame, gear) in [
        ("18F00503#7DFFFF7DFFFFFFFF", 1),
        ("18F00503#7DFFFF7CFFFFFFFF", 2),
    ] {
        let mut p = pipeline();
        can(&mut p, 0, 100, frame);
        let said = tick(&mut p, 100);
        assert_eq!(said[0].data[1] & 0x03, gear, "{frame}");
    }
}

/// SPEC-0252, criteria 4 and 10: the transmission's message heard again from the network is not
/// taken for another gearbox.
#[test]
fn the_transmissions_message_heard_again_stops_nothing() {
    let mut p = pipeline();
    can(&mut p, 0, 100, GEAR);
    let said = tick(&mut p, 100);
    let data: String = said[0].data.iter().map(|b| format!("{b:02X}")).collect();
    can(&mut p, 2, 200, &format!("09F20523#{data}"));
    tick(&mut p, 200);
    can(&mut p, 0, 700, GEAR);
    assert_eq!(groups(&tick(&mut p, 700)), [127_493]);
}
