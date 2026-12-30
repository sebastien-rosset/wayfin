use super::*;

/// The bytes of a record as a watch writes it.
fn bytes(watch: u8, sequence: u16, second: u32, tenth: u8) -> [u8; LENGTH] {
    let mut bytes = [0; LENGTH];
    bytes[0] = watch;
    bytes[1..3].copy_from_slice(&sequence.to_le_bytes());
    bytes[3..7].copy_from_slice(&second.to_le_bytes());
    bytes[7] = tenth;
    bytes
}

/// The record with this sequence number of a watch that started at second 1000.
fn record(watch: u8, sequence: u16) -> Record {
    let second = 1000 + u32::from(sequence) / 2;
    let tenth = if sequence % 2 == 0 { 0 } else { 5 };
    Record::parse(&bytes(watch, sequence, second, tenth)).expect("a record")
}

fn oldest(watch: u8, sequence: u16) -> Record {
    Record {
        oldest: true,
        ..record(watch, sequence)
    }
}

fn confirmed(received: &Received, watch: u8) -> Option<u16> {
    received.confirmation(watch).map(|[number, low, high]| {
        assert_eq!(number, watch);
        u16::from_le_bytes([low, high])
    })
}

// SPEC-0232, criterion 6.
#[test]
fn a_record_is_read_field_by_field() {
    let mut given = bytes(37, 0x1234, 0x6000_0001, 0x85);
    for (at, value) in [1i16, -2, 1000, -32768, 32767, 0].into_iter().enumerate() {
        given[8 + 2 * at..10 + 2 * at].copy_from_slice(&value.to_le_bytes());
    }
    let record = Record::parse(&given).expect("a record");
    assert_eq!(
        record,
        Record {
            watch: 37,
            sequence: 0x1234,
            second: 0x6000_0001,
            tenth: 5,
            oldest: true,
            acceleration: [1, -2, 1000],
            turning: [-32768, 32767, 0],
        }
    );
}

// SPEC-0232, criterion 6.
#[test]
fn what_is_not_a_record_is_refused() {
    let good = bytes(1, 2, 3, 9);
    assert!(Record::parse(&good).is_ok());
    assert_eq!(Record::parse(&good[..19]), Err(NotARecord));
    assert_eq!(Record::parse(&[0; 21]), Err(NotARecord));
    assert_eq!(Record::parse(&[]), Err(NotARecord));
    for tenth in [10, 0x7f, 0x8a, 0xff] {
        assert_eq!(Record::parse(&bytes(1, 2, 3, tenth)), Err(NotARecord));
    }
}

// SPEC-0232, criterion 7.
#[test]
fn a_record_received_twice_is_new_once_and_watches_are_apart() {
    let mut received = Received::default();
    assert!(received.take(&record(1, 4)));
    assert!(!received.take(&record(1, 4)));
    assert!(!received.take(&oldest(1, 4)));
    assert!(received.take(&record(2, 4)));
    // The same number at another time is another record: the watch counts again.
    let later = Record {
        second: 9000,
        ..record(1, 4)
    };
    assert!(received.take(&later));
}

// SPEC-0232, criterion 4.
#[test]
fn what_is_confirmed_stops_before_the_first_missing_record() {
    let mut received = Received::default();
    received.take(&oldest(1, 10));
    received.take(&record(1, 11));
    received.take(&record(1, 13));
    assert_eq!(confirmed(&received, 1), Some(11));
    received.take(&record(1, 12));
    assert_eq!(confirmed(&received, 1), Some(13));
    assert_eq!(confirmed(&received, 2), None);
}

// SPEC-0232, criterion 4.
#[test]
fn nothing_is_confirmed_before_the_oldest_record_of_a_watch_has_come() {
    let mut received = Received::default();
    received.take(&record(1, 11));
    received.take(&record(1, 12));
    assert_eq!(confirmed(&received, 1), None);
    received.take(&oldest(1, 10));
    assert_eq!(confirmed(&received, 1), Some(12));
}

// SPEC-0232, criterion 3.
#[test]
fn records_that_the_watch_dropped_do_not_stop_the_confirmations() {
    let mut received = Received::default();
    received.take(&oldest(1, 0));
    received.take(&oldest(1, 500));
    received.take(&record(1, 501));
    assert_eq!(confirmed(&received, 1), Some(501));
}

// SPEC-0232, criterion 4: the numbers wrap.
#[test]
fn confirmations_go_on_across_the_wrap_of_the_numbers() {
    let mut received = Received::default();
    let at = |sequence: u16, second: u32| Record {
        second,
        ..record(1, sequence)
    };
    received.take(&Record {
        oldest: true,
        ..at(u16::MAX, 5000)
    });
    received.take(&at(0, 5001));
    received.take(&at(1, 5001));
    assert_eq!(confirmed(&received, 1), Some(1));
}

// SPEC-0232, criterion 4: a watch whose app started again.
#[test]
fn records_of_an_earlier_run_are_not_confirmed_for_a_later_one() {
    let mut received = Received::default();
    received.take(&oldest(1, 0));
    for sequence in 1..10 {
        received.take(&record(1, sequence));
    }
    let again = |sequence: u16| Record {
        second: 9000,
        ..record(1, sequence)
    };
    received.take(&Record {
        oldest: true,
        ..again(3)
    });
    assert_eq!(confirmed(&received, 1), Some(3));
}

proptest::proptest! {
    // SPEC-0232, criterion 6.
    #[test]
    fn no_bytes_panic(bytes in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..64)) {
        let mut received = Received::default();
        if let Ok(record) = Record::parse(&bytes) {
            received.take(&record);
            let _ = received.confirmation(record.watch);
        }
    }
}

// SPEC-0232, criterion 7: what a watch can send again is remembered.
#[test]
fn the_newest_records_of_a_watch_are_remembered_and_no_more() {
    let mut received = Received::default();
    let kept = u16::try_from(REMEMBERED).expect("small");
    for sequence in 0..kept {
        received.take(&record(1, sequence));
    }
    assert!(!received.take(&record(1, 0)));
    received.take(&record(1, kept));
    assert!(!received.take(&record(1, 1)));
    assert!(received.take(&record(1, 0)));
}

// SPEC-0232, criterion 4: records of one tenth of a second.
#[test]
fn a_record_of_the_same_time_as_the_oldest_is_confirmed_after_it() {
    let mut received = Received::default();
    let same = |sequence: u16| Record {
        second: 2000,
        tenth: 0,
        ..record(1, sequence)
    };
    received.take(&Record {
        oldest: true,
        ..same(0)
    });
    received.take(&same(1));
    assert_eq!(confirmed(&received, 1), Some(1));
}
