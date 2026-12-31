use super::{current_constants, current_stations, mean_level, tide_constants, tide_stations};

// SPEC-0256, criterion 7
#[test]
fn what_is_not_an_answer_is_refused() {
    for bytes in [&b""[..], b"<html>", b"[]", br#"{"stations":1}"#] {
        assert!(tide_stations(bytes).is_err());
        assert!(current_stations(bytes).is_err());
        assert!(tide_constants(bytes).is_err());
        assert!(current_constants(bytes, 1).is_err());
        assert!(mean_level(bytes).is_err());
    }
    // An id that would change the address, and a place off the earth.
    let listed = br#"{"stations":[
        {"id":"1/../x","name":"a","lat":0,"lng":0,"tidal":true},
        {"id":"2?bin=1","name":"b","lat":0,"lng":0,"tidal":true},
        {"id":"3","name":"c","lat":91,"lng":0,"tidal":true},
        {"id":"4","name":"d","lat":0,"lng":0,"tidal":false},
        {"id":"5","name":"e","lat":0,"lng":0,"tidal":true}]}"#;
    let ids: Vec<_> = tide_stations(listed)
        .expect("a list")
        .into_iter()
        .map(|station| station.id)
        .collect();
    assert_eq!(ids, ["5"]);
}
