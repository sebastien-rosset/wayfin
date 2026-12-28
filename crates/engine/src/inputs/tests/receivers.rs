//! SPEC-0181, criteria 3 and 6: what receivers say, in the pipeline.

use super::*;

#[test]
fn satellites_from_sentences_and_messages_and_the_error_of_the_position() {
    let mut p = gateways(&["bus", "gps1", "gps2"], &[ACTISENSE, None, None]);
    let fix = "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,";
    line(&mut p, 1, 100, sentence(fix));
    line(
        &mut p,
        2,
        100,
        sentence("GPGST,123519,1.0,2,1,0,6.0,8.0,9.0"),
    );
    line(
        &mut p,
        1,
        101,
        sentence("GPGST,123519,1.0,2,1,0,3.0,4.0,9.0"),
    );
    line(&mut p, 1, 102, sentence("GPGSV,1,1,01,07,40,083,46"));
    line(
        &mut p,
        1,
        103,
        sentence("GPGSA,A,3,07,,,,,,,,,,,,1.8,1.0,1.5"),
    );
    line(
        &mut p,
        0,
        104,
        n2k(129_540, 15, &[("satsInView", 1), ("prn", 9)]),
    );
    p.tick(ms(200));
    let key = Key::own("navigation.gnss.positionError").expect("path");
    let reading = p.cell().load().get(&key, ms(200)).expect("an error");
    assert_eq!(reading.value, Value::Number(5.0));
    let receivers = p.receivers().load();
    let used: Vec<_> = receivers
        .iter()
        .map(|r| {
            let seen: Vec<_> = r.satellites.iter().map(|s| (s.number, s.used)).collect();
            (r.device.as_str().to_owned(), seen)
        })
        .collect();
    assert_eq!(used.len(), 2, "{used:?}");
    assert_eq!(
        used[0],
        ("nmea0183:gps1:".to_owned(), vec![(7, Some(true))])
    );
    assert!(used[1].0.starts_with("nmea2000:bus:"), "{used:?}");
    assert_eq!(used[1].1.first().map(|s| s.0), Some(9));
}
