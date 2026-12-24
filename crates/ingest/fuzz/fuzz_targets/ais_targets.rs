//! SPEC-0066 criterion 12, SPEC-0079 (at most 100 safety messages and 20 parts of a target), and the received course of SPEC-0069: any lines on two connections, at any times, into the targets of a store: no
//! panic, never more than 2000 targets, and no motion fresh after its limit. The first byte of a line
//! picks the connection, whether the store ticks and the bits of an AIS payload to use instead of the
//! line, and the next two the time.
#![no_main]

use std::time::Duration;

use ingest::mapping::ais::{Said, said};
use ingest::mapping::{Origin, store_config};
use ingest::nmea0183::ais::{Bits, decode};
use ingest::nmea0183::parse::Talker;
use ingest::receive::{Received, Sentences};
use libfuzzer_sys::fuzz_target;
use engine_api::{Freshness, Monotonic, SourceId};
use navcore::store::Store;

fuzz_target!(|data: &[u8]| {
    let origins = [Origin::new("a"), Origin::new("b")];
    let sources = ["nmea0183:a:AIVDM", "nmea0183:b:AIVDM"].map(SourceId::new);
    let mut connections = origins.clone().map(Sentences::new);
    let mut store = Store::new(store_config(&origins));
    let mut latest = 0;
    for line in data.split(|&b| b == b'\n') {
        let [how, high, low, rest @ ..] = line else {
            continue;
        };
        let seconds = u64::from(u16::from_be_bytes([*high, *low]));
        let at = Monotonic::from_secs(seconds);
        let index = usize::from(how & 1);
        let received = if how & 2 == 0 {
            connections[index].receive(Duration::from_secs(seconds), rest)
        } else {
            // Straight to the decoder: no checksum and no armour to guess.
            let bits = rest
                .iter()
                .flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 == 1));
            let (Ok(message), Some(talker)) = (decode(&Bits::from_bits(bits)), Talker::new("AI"))
            else {
                continue;
            };
            Ok(Received::Ais(
                sources[index].clone(),
                said(&message, how & 4 != 0, talker),
            ))
        };
        match received {
            Ok(Received::Ais(source, Said::Target { mmsi, report })) => {
                store.apply_target(at, mmsi, &source, *report);
            }
            Ok(Received::Ais(source, Said::OwnMmsi(mmsi))) => {
                store.apply_own_mmsi(at, &source, mmsi);
            }
            Ok(Received::Course(sender, statement)) => store.apply_course(at, &sender, *statement),
            _ => {}
        }
        if how & 8 != 0 {
            store.tick(at);
            latest = latest.max(seconds);
        }
    }
    store.tick(Monotonic::from_secs(latest));
    let snapshot = store.cell().load();
    let courses = snapshot.received_courses(Monotonic::from_secs(latest));
    assert!(courses.len() <= 16);
    assert!(snapshot.targets().len() <= 2000);
    assert!(snapshot.safety_messages().len() <= 100);
    for target in snapshot.targets() {
        assert!(target.extents(Monotonic::from_secs(latest)).count() <= 20);
        for now in [0, latest, latest + 60, latest + 600] {
            let now = Monotonic::from_secs(now);
            let Some(motion) = target.motion(now) else {
                continue;
            };
            let received = motion.group.received;
            if motion.freshness == Freshness::Fresh {
                assert!(now.since(received) <= motion.group.value.fresh_for);
                assert!(received <= now.plus(Duration::from_secs(10)));
            }
        }
    }
});
