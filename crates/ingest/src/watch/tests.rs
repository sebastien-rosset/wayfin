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
            helm: Helm::NotSaid,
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

// SPEC-0234, criteria 2 and 4: a value is a count of its step, rounded, held to 24 bits.
#[test]
fn a_value_is_the_nearest_count_of_its_step() {
    assert_eq!(in_steps(3.257, 0.01), Some(326));
    assert_eq!(in_steps(-0.7846, 0.001), Some(-785));
    assert_eq!(in_steps(8_388_607.0, 1.0), Some(8_388_607));
    assert_eq!(in_steps(-8_388_608.0, 1.0), Some(-8_388_608));
    assert_eq!(in_steps(8_388_608.0, 1.0), None);
    assert_eq!(in_steps(-8_388_609.0, 1.0), None);
    assert_eq!(in_steps(f64::NAN, 1.0), None);
    assert_eq!(in_steps(f64::INFINITY, 1.0), None);
}

// SPEC-0234, criteria 2 and 6: four values to a message, little-endian.
#[test]
fn values_are_packed_four_to_a_message() {
    let values = [(1, 1), (2, -2), (3, 0x01_02_03), (4, 4), (16, 5)];
    assert_eq!(
        values_messages(&values, false),
        vec![
            vec![1, 1, 1, 0, 0, 2, 0xfe, 0xff, 0xff, 3, 3, 2, 1, 4, 4, 0, 0],
            vec![1, 16, 5, 0, 0],
        ]
    );
    assert!(values_messages(&[], false).is_empty());
}

// SPEC-0234, criterion 3: values of a replayed log go in messages of their own kind, so that no
// lost message can make them pass for the boat's.
#[test]
fn replayed_values_say_so_in_every_message() {
    let values = [(1, 1), (2, 2), (3, 3), (4, 4), (16, 5)];
    let replayed = values_messages(&values, true);
    let live = values_messages(&values, false);
    assert_eq!(replayed.len(), 2);
    for (replayed, live) in replayed.iter().zip(&live) {
        assert_eq!(replayed[0], 3);
        assert_eq!(replayed[1..], live[1..]);
    }
}

// SPEC-0234, criterion 6: a name is cut between characters.
#[test]
fn a_name_is_cut_between_characters_to_fit() {
    assert_eq!(name_message("Mark"), Some(b"\x02Mark".to_vec()));
    assert_eq!(name_message(""), None);
    // Eighteen letters and a character of two bytes: the whole character goes.
    let long = format!("{}é", "a".repeat(18));
    let message = name_message(&long).expect("a message");
    assert_eq!(message.len(), 19);
    assert_eq!(&message[1..], "a".repeat(18).as_bytes());
    assert_eq!(name_message(&"b".repeat(40)).map(|m| m.len()), Some(LENGTH));
}

// SPEC-0236, criterion 7.
#[test]
fn the_helm_mark_is_read_beside_the_tenth() {
    for (mark, tenth, helm, oldest) in [
        (0x09, 9, Helm::NotSaid, false),
        (0x10, 0, Helm::At, false),
        (0x25, 5, Helm::Off, false),
        (0x99, 9, Helm::At, true),
    ] {
        let record = Record::parse(&bytes(1, 2, 3, mark)).expect("a record");
        assert_eq!(
            (record.tenth, record.helm, record.oldest),
            (tenth, helm, oldest)
        );
    }
}

// SPEC-0236, criterion 7.
#[test]
fn a_state_of_three_a_high_tenth_or_the_free_bit_is_refused() {
    for mark in [0x30, 0x35, 0x0a, 0x1a, 0x40, 0x45, 0xc0] {
        assert_eq!(Record::parse(&bytes(1, 2, 3, mark)), Err(NotARecord));
    }
}
