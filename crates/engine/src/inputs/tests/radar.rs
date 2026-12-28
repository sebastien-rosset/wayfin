//! SPEC-0182: radar targets in the pipeline, from both protocols.

use engine_api::{AngleReference, RadarStatus};

use super::*;

#[test]
fn a_ttm_and_the_tracked_target_message_give_the_same_target() {
    let mut p = gateways(&["bus", "radar"], &[ACTISENSE, None]);
    let ttm = "RATTM,07,1.00,90.0,T,10.0,180.0,T,0.50,6.0,N,,T,,,A";
    line(&mut p, 1, 100, sentence(ttm));
    let codes = [
        ("targetId", 7),
        ("trackStatus", 2),
        ("bearingReference", 0),
        ("bearing", 15_708),
        ("distance", 185_200),
        ("course", 31_416),
        ("speed", 514),
        ("cpa", 92_600),
        ("tcpa", 360_000),
    ];
    line(&mut p, 0, 100, n2k(128_520, 28, &codes));
    p.tick(ms(200));
    let targets = p.radar().load();
    assert_eq!(targets.len(), 2, "{targets:?}");
    for target in targets.iter() {
        assert_eq!(target.number, 7);
        assert_eq!(target.status, Some(RadarStatus::Tracking));
        let track = target.track.expect("a track").value;
        assert!((track.distance.expect("distance") - 1852.0).abs() < 0.1);
        assert!((track.speed.expect("speed") - 5.14).abs() < 0.01);
        assert!((track.cpa.expect("cpa") - 926.0).abs() < 0.1);
        assert!((track.tcpa.expect("tcpa") - 360.0).abs() < 0.1);
        let bearing = track.bearing.expect("bearing");
        assert_eq!(bearing.reference, AngleReference::True);
        assert!((bearing.angle.degrees() - 90.0).abs() < 0.01);
    }
}

// Criterion 2.
#[test]
fn the_water_speed_of_a_vhw_comes_before_that_of_a_vbw() {
    let mut p = pipeline(&["log"]);
    line(&mut p, 0, 100, sentence("VMVBW,4.0,0.0,A,,,V"));
    line(&mut p, 0, 101, sentence("IIVHW,,T,,M,05.0,N,,K"));
    line(&mut p, 0, 102, sentence("VMVBW,4.0,0.0,A,,,V"));
    p.tick(ms(200));
    let key = Key::own("navigation.speedThroughWater").expect("path");
    let reading = p.cell().load().get(&key, ms(200)).expect("a speed");
    assert_eq!(reading.value, Value::Number(5.0 * 1852.0 / 3600.0));
}

// Criterion 13.
#[test]
fn a_removed_connection_takes_its_radar_targets_with_it() {
    let mut p = pipeline(&["radar"]);
    let ttm = "RATTM,07,1.00,90.0,T,10.0,180.0,T,0.50,6.0,N,,T,,,A";
    line(&mut p, 0, 100, sentence(ttm));
    p.tick(ms(200));
    assert_eq!(p.radar().load().len(), 1);
    p.remove(0);
    p.tick(ms(300));
    assert!(p.radar().load().is_empty());
}
