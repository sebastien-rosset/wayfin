use std::sync::mpsc;

use super::*;

// SPEC-0232, criterion 4: what is to be notified goes to the radio's thread.
#[test]
fn what_is_notified_is_handed_to_the_radio() {
    let (_said, heard) = mpsc::sync_channel(1);
    let (notify, values) = mpsc::sync_channel(1);
    let peripheral = Peripheral {
        heard,
        notify,
        _stop: radio::Stop::default(),
    };
    peripheral.notify(3, vec![5, 1, 0]);
    // The radio is behind: the newer value is lost, and nothing waits.
    peripheral.notify(3, vec![5, 2, 0]);
    assert_eq!(values.try_iter().collect::<Vec<_>>(), [(3, vec![5, 1, 0])]);
}
