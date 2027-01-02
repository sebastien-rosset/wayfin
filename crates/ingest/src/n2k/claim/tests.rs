//! SPEC-0190, criteria 2 to 6: claiming and keeping an address, on a manual clock.

use std::time::Duration;

use crate::n2k::Message;
use crate::n2k::typed::{Typed, typed};

use super::{Claimer, Identity, NO_ADDRESS};

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn identity() -> Identity {
    Identity {
        unique: 1234,
        address: 100,
    }
}

fn message(pgn: u32, source: u8, destination: Option<u8>, data: Vec<u8>) -> Message {
    Message {
        pgn,
        priority: 6,
        source,
        destination,
        time: None,
        data,
    }
}

fn claim(source: u8, name: u64) -> Message {
    message(60_928, source, None, name.to_le_bytes().to_vec())
}

fn request(source: u8, destination: Option<u8>, pgn: u32) -> Message {
    let data = pgn.to_le_bytes()[..3].to_vec();
    message(59_904, source, destination, data)
}

/// A claimer that holds its address.
fn joined() -> Claimer {
    let mut claimer = Claimer::new(identity());
    claimer.start(ms(0));
    claimer.tick(ms(1000));
    claimer.tick(ms(2000));
    assert_eq!(claimer.address(), Some(100));
    claimer
}

fn pgns(sent: &[Message]) -> Vec<u32> {
    sent.iter().map(|m| m.pgn).collect()
}

/// Criterion 2.
#[test]
fn it_asks_then_claims_then_holds_after_the_waits() {
    let mut claimer = Claimer::new(identity());
    let first = claimer.start(ms(0));
    assert_eq!(
        first,
        [request(NO_ADDRESS, None, 60_928)].map(|mut m| {
            m.priority = first[0].priority;
            m
        })
    );
    assert!(claimer.tick(ms(999)).is_empty());
    let claimed = claimer.tick(ms(1000));
    assert_eq!(pgns(&claimed), [60_928]);
    assert_eq!(claimed[0].source, 100);
    assert!(claimer.tick(ms(1999)).is_empty());
    assert_eq!(claimer.address(), None);
    claimer.tick(ms(2000));
    assert_eq!(claimer.address(), Some(100));
}

#[test]
fn its_name_is_a_pc_gateway_of_the_marine_industry() {
    let name = Claimer::new(identity()).name();
    let Some(Typed::AddressClaim(said)) = typed(60_928, &name.to_le_bytes()) else {
        panic!("a claim");
    };
    assert_eq!(said.unique_number, Some(1234));
    assert_eq!(said.manufacturer_code, Some(super::MANUFACTURER));
    assert_eq!(said.device_function, Some(130));
    assert_eq!(said.arbitrary_address_capable, Some(true));
}

/// Criterion 3.
#[test]
fn a_lower_name_takes_the_address_and_a_higher_one_does_not() {
    let mut claimer = joined();
    let again = claimer.hear(ms(3000), &claim(100, u64::MAX - 1));
    assert_eq!(pgns(&again), [60_928]);
    assert_eq!(again[0].source, 100);
    assert_eq!(claimer.address(), Some(100));
    let moved = claimer.hear(ms(4000), &claim(100, 1));
    assert_eq!(pgns(&moved), [60_928]);
    assert_eq!(moved[0].source, 101);
    assert_eq!(claimer.address(), None);
    claimer.tick(ms(5000));
    assert_eq!(claimer.address(), Some(101));
}

/// Criterion 2: an address that is heard to be taken is not asked for.
#[test]
fn an_address_claimed_while_asking_is_left_alone() {
    let mut claimer = Claimer::new(identity());
    claimer.start(ms(0));
    claimer.hear(ms(500), &claim(100, 1));
    let claimed = claimer.tick(ms(1000));
    assert_eq!(claimed[0].source, 101);
}

/// Criterion 4.
#[test]
fn with_no_address_free_it_says_it_cannot_claim() {
    let mut claimer = Claimer::new(identity());
    claimer.start(ms(0));
    for address in 0..=251 {
        claimer.hear(ms(500), &claim(address, u64::from(address) + 1));
    }
    let said = claimer.tick(ms(1000));
    assert_eq!(pgns(&said), [60_928]);
    assert_eq!(said[0].source, NO_ADDRESS);
    assert!(claimer.failed());
    assert!(claimer.tick(ms(120_000)).is_empty());
    let asked = claimer.hear(ms(121_000), &request(1, None, 60_928));
    assert_eq!(asked[0].source, NO_ADDRESS);
}

/// Criterion 5.
#[test]
fn requests_are_answered_when_for_the_engine_or_for_all() {
    let mut claimer = joined();
    for destination in [None, Some(100)] {
        let said = claimer.hear(ms(3000), &request(5, destination, 60_928));
        assert_eq!(pgns(&said), [60_928]);
        let said = claimer.hear(ms(3000), &request(5, destination, 126_996));
        assert_eq!(pgns(&said), [126_996]);
        let Some(Typed::ProductInformation(_)) = typed(126_996, &said[0].data) else {
            panic!("product information");
        };
        let said = claimer.hear(ms(3000), &request(5, destination, 126_464));
        assert_eq!(pgns(&said), [126_464, 126_464]);
    }
    assert!(
        claimer
            .hear(ms(3000), &request(5, Some(7), 60_928))
            .is_empty()
    );
    // Anything else is refused only when it was asked of the engine.
    assert!(
        claimer
            .hear(ms(3000), &request(5, None, 129_025))
            .is_empty()
    );
    let refused = claimer.hear(ms(3000), &request(5, Some(100), 129_025));
    assert_eq!(pgns(&refused), [59_392]);
    assert_eq!(refused[0].destination, Some(5));
    assert_eq!(refused[0].data[0], 1);
    assert_eq!(&refused[0].data[5..], [0x01, 0xF8, 0x01]);
}

/// Criterion 5.
#[test]
fn a_heartbeat_every_sixty_seconds() {
    let mut claimer = joined();
    let beats: Vec<u64> = (3..=200)
        .filter(|second| pgns(&claimer.tick(ms(second * 1000))).contains(&126_993))
        .collect();
    assert_eq!(beats, [62, 122, 182]);
}

/// Criterion 6.
#[test]
fn the_same_identity_gives_the_same_name_and_first_address() {
    let first = Claimer::new(identity());
    let mut second = Claimer::new(identity());
    assert_eq!(first.name(), second.name());
    second.start(ms(0));
    assert_eq!(second.tick(ms(1000))[0].source, 100);
}

/// Criterion 2: every field of the NAME is in its place: unique number 1234, manufacturer 2040,
/// function 130, class 25, industry group 4, and able to take any address.
#[test]
fn every_field_of_the_name_is_in_its_place() {
    assert_eq!(identity().name(), 0xc0328200ff0004d2);
}

/// Criteria 3 and 4: the claim can be sent again once an address is asked for, and not before.
#[test]
fn the_last_claim_can_be_made_again() {
    let mut claimer = Claimer::new(identity());
    assert_eq!(claimer.claim_again(), None);
    claimer.start(ms(0));
    assert_eq!(claimer.claim_again(), None);
    claimer.tick(ms(1000));
    assert_eq!(claimer.claim_again().map(|m| m.source), Some(100));
    claimer.tick(ms(2000));
    assert_eq!(claimer.claim_again().map(|m| m.source), Some(100));
    assert!(!claimer.failed());

    let mut none = Claimer::new(identity());
    none.start(ms(0));
    for address in 0..=251 {
        none.hear(ms(500), &claim(address, u64::from(address) + 1));
    }
    none.tick(ms(1000));
    assert_eq!(none.claim_again().map(|m| m.source), Some(NO_ADDRESS));
}

/// Criterion 3: a claim of another address changes nothing, however low the NAME.
#[test]
fn a_claim_of_another_address_does_not_move_it() {
    let mut claimer = joined();
    let asked = claimer.hear(ms(3000), &claim(99, 1));
    // It is only asked who it is.
    assert_eq!(pgns(&asked), [59_904]);
    assert_eq!(claimer.address(), Some(100));
}

// SPEC-0190, criterion 14: everybody is asked once the address is held, and a newcomer once.
#[test]
fn product_information_is_asked_of_all_once_and_of_each_newcomer_once() {
    let mut claimer = Claimer::new(identity());
    claimer.start(ms(0));
    claimer.hear(ms(500), &claim(5, 1));
    claimer.tick(ms(1000));
    let asked = claimer.tick(ms(2000));
    assert_eq!(pgns(&asked), [59_904]);
    assert_eq!(asked[0].destination, None);
    assert_eq!(asked[0].source, 100);
    assert_eq!(asked[0].data, [0x14, 0xF0, 0x01]);
    // One heard while joining is not asked again, also when it claims again or moves.
    assert!(claimer.hear(ms(3000), &claim(5, 1)).is_empty());
    assert!(claimer.hear(ms(3000), &claim(6, 1)).is_empty());
    let newcomer = claimer.hear(ms(4000), &claim(7, 2));
    assert_eq!(pgns(&newcomer), [59_904]);
    assert_eq!(newcomer[0].destination, Some(7));
    assert!(claimer.hear(ms(5000), &claim(7, 2)).is_empty());
}

/// Criterion 5: the lists go to who asked, or to all when the asker has no address.
#[test]
fn the_lists_go_to_who_asked() {
    let mut claimer = joined();
    for (source, to) in [(5, Some(5)), (251, Some(251)), (NO_ADDRESS, None)] {
        let said = claimer.hear(ms(3000), &request(source, None, 126_464));
        assert!(said.iter().all(|m| m.destination == to), "{source}");
    }
}

/// Criterion 5: each heartbeat counts one on.
#[test]
fn heartbeats_are_numbered_in_turn() {
    let mut claimer = joined();
    let numbers: Vec<u8> = [62, 122, 182]
        .iter()
        .flat_map(|second| claimer.tick(ms(second * 1000)))
        .map(|beat| {
            let Some(Typed::Heartbeat(said)) = typed(126_993, &beat.data) else {
                panic!("a heartbeat");
            };
            said.sequence_counter.expect("a number")
        })
        .collect();
    assert_eq!(numbers, [0, 1, 2]);
}
