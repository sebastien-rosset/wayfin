//! Tests for SPEC-0076, criterion 2: the MMSI of a text.

use super::*;

#[test]
fn mmsi_of_a_vessel() {
    assert_eq!(mmsi("211000001"), Some(211_000_001));
    assert_eq!(mmsi("000000007"), Some(7));
    for text in [
        "",
        "21100000",
        "2110000010",
        "21100000a",
        "+21100000",
        "000000000",
        "970000001",
        "972000001",
        "974000001",
    ] {
        assert_eq!(mmsi(text), None, "{text:?}");
    }
}
