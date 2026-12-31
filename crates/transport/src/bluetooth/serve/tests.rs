#![allow(clippy::expect_used)]

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc;

use super::*;

const OFFER: Offer = Offer {
    name: "boat",
    service: 1,
    written: 2,
    notified: &[3, 4],
};

/// A radio that says what it is told to, and stops the service when it has no more to say.
struct Fake {
    powered: VecDeque<bool>,
    events: VecDeque<Option<Event>>,
    calls: Vec<String>,
    stop: Arc<AtomicBool>,
}

impl Fake {
    fn new(powered: &[bool], events: Vec<Option<Event>>) -> Self {
        Self {
            powered: powered.iter().copied().collect(),
            events: events.into(),
            calls: Vec::new(),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Radio for Fake {
    async fn powered(&mut self) -> Result<bool, String> {
        let next = self.powered.pop_front().expect("asked once too often");
        Ok(next)
    }

    async fn add_service(&mut self, offer: &Offer) -> Result<(), String> {
        self.calls.push(format!("service {}", offer.service));
        Ok(())
    }

    async fn advertise(&mut self, offer: &Offer) -> Result<(), String> {
        self.calls.push(format!("advertise {}", offer.name));
        Ok(())
    }

    async fn stop_advertising(&mut self) {
        self.calls.push("stop".to_owned());
    }

    async fn notify(&mut self, characteristic: u128, value: Vec<u8>) -> Result<(), String> {
        self.calls
            .push(format!("notify {characteristic} {value:?}"));
        Ok(())
    }

    async fn next(&mut self) -> Option<Event> {
        match self.events.pop_front() {
            Some(event) => event,
            None => {
                self.stop.store(true, Ordering::Release);
                Some(Event::Other)
            }
        }
    }
}

/// Runs the service with these values waiting to be notified. Gives how it ended and what was heard.
fn run(
    radio: &mut Fake,
    values: &[(u128, &[u8])],
    patience: Duration,
) -> (Result<(), String>, Vec<Heard>) {
    let (said, heard) = mpsc::sync_channel(64);
    let (notify, waiting) = mpsc::sync_channel(64);
    for &(characteristic, value) in values {
        notify
            .send((characteristic, value.to_vec()))
            .expect("queued");
    }
    let stop = Arc::clone(&radio.stop);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime");
    let ended = runtime.block_on(serve(radio, &OFFER, &said, &waiting, &stop, patience));
    drop(said);
    (ended, heard.iter().collect())
}

const LONG: Duration = Duration::from_secs(3600);

fn written(characteristic: u128, byte: u8) -> Option<Event> {
    Some(Event::Written {
        characteristic,
        value: vec![byte],
    })
}

// SPEC-0232, criteria 4 and 11.
#[test]
fn the_service_is_offered_writes_are_heard_and_values_notified() {
    let mut radio = Fake::new(&[true], vec![written(2, 7), written(3, 8)]);
    let (ended, heard) = run(&mut radio, &[(3, &[1, 2, 3]), (4, &[9])], LONG);
    assert_eq!(ended, Ok(()));
    // Only what was written to the written characteristic.
    assert_eq!(heard, vec![Heard::Written(vec![7])]);
    assert_eq!(
        radio.calls,
        [
            "service 1",
            "advertise boat",
            "notify 3 [1, 2, 3]",
            "notify 4 [9]",
            "stop"
        ]
    );
}

// SPEC-0232, criterion 11.
#[test]
fn bluetooth_turned_off_is_said_and_the_service_is_advertised_again() {
    let events = vec![
        Some(Event::Power(true)),
        Some(Event::Power(false)),
        Some(Event::Power(true)),
        Some(Event::Power(true)),
    ];
    let mut radio = Fake::new(&[true], events);
    let (ended, heard) = run(&mut radio, &[], LONG);
    assert_eq!(ended, Ok(()));
    assert_eq!(heard, vec![Heard::Problem("Bluetooth is off".to_owned())]);
    assert_eq!(
        radio.calls,
        ["service 1", "advertise boat", "advertise boat", "stop"]
    );
}

// SPEC-0232, criterion 11.
#[test]
fn bluetooth_that_does_not_come_on_is_said_once_after_a_while() {
    let mut radio = Fake::new(&[false, false, true], vec![]);
    let (ended, heard) = run(&mut radio, &[], Duration::ZERO);
    assert_eq!(ended, Ok(()));
    assert_eq!(
        heard,
        vec![Heard::Problem(
            "Bluetooth is off, or this program may not use it".to_owned()
        )]
    );

    let mut radio = Fake::new(&[false, true], vec![]);
    let (_, heard) = run(&mut radio, &[], LONG);
    assert!(heard.is_empty(), "{heard:?}");
}

#[test]
fn stopping_before_bluetooth_is_on_offers_nothing() {
    let mut radio = Fake::new(&[false], vec![]);
    radio.stop.store(true, Ordering::Release);
    let (ended, _) = run(&mut radio, &[], LONG);
    assert_eq!(ended, Ok(()));
    assert!(radio.calls.is_empty());
}

#[test]
fn a_radio_with_no_more_to_say_is_an_error() {
    let mut radio = Fake::new(&[true], vec![None]);
    let (ended, _) = run(&mut radio, &[], LONG);
    assert_eq!(ended, Err("Bluetooth stopped".to_owned()));
}
