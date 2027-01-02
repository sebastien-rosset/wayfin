use super::{current_constants, current_stations, levels, tide_constants, tide_stations};

// SPEC-0256, criterion 7
#[test]
fn what_is_not_an_answer_is_refused() {
    for bytes in [&b""[..], b"<html>", b"[]", br#"{"stations":1}"#] {
        assert!(tide_stations(bytes).is_err());
        assert!(current_stations(bytes).is_err());
        assert!(tide_constants(bytes).is_err());
        assert!(current_constants(bytes, 1).is_err());
        assert!(levels(bytes).is_err());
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

// SPEC-0256, criterion 1
#[test]
fn a_current_station_is_taken_at_its_shallowest_depth() {
    let bin = |bin: u8, depth: &str| {
        format!(
            r#"{{"id":"A","name":"a","lat":0,"lng":0,"type":"H","currbin":{bin},"depth":{depth}}}"#
        )
    };
    let chosen = |bins: &[String]| {
        let list = format!(r#"{{"stations":[{}]}}"#, bins.join(","));
        current_stations(list.as_bytes()).expect("a list")[0].bin
    };
    for bins in [
        [bin(1, "9"), bin(2, "4"), bin(3, "null")],
        [bin(3, "null"), bin(2, "4"), bin(1, "9")],
        [bin(2, "4"), bin(3, "null"), bin(1, "9")],
    ] {
        assert_eq!(chosen(&bins), Some((2, Some(4.0))), "{bins:?}");
    }
    assert_eq!(chosen(&[bin(5, "null"), bin(6, "null")]), Some((5, None)));
}

/// SPEC-0342, criterion 5.
#[test]
fn offsets_that_cannot_be_used_are_refused() {
    let tide = include_str!("../testdata/9440573-tidepredoffsets.json");
    assert!(super::tide_offsets(tide.as_bytes()).is_ok());
    let current = include_str!("../testdata/PUG1716-offsets.json");
    assert!(super::current_offsets(current.as_bytes()).is_ok());
    for changed in [
        tide.replace("\"R\"", "\"X\""),
        tide.replace("1.12", "null"),
        tide.replace("9439040", "../x"),
        "{}".to_owned(),
    ] {
        assert!(
            super::tide_offsets(changed.as_bytes()).is_err(),
            "{changed}"
        );
    }
    for changed in [
        current.replace("0.48", "-1"),
        current.replace("325.0", "null"),
        current.replace("PUG1703", "a/b"),
        "[]".to_owned(),
    ] {
        assert!(
            super::current_offsets(changed.as_bytes()).is_err(),
            "{changed}"
        );
    }
}
