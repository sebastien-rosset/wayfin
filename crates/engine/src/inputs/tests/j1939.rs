//! SPEC-0193, criteria 3 and 8: a J1939 engine behind a gateway that passes CAN frames.

use engine_api::Condition::{Active, Ended};
use engine_api::{Priority, Value};

use super::*;

/// Fault codes of engine 1 broadcast over two frames: oil pressure and coolant temperature, red stop lamp.
const TWO_FAULTS: [&str; 3] = [
    "17:33:21.000 R 1CECFF00 20 0A 00 02 FF CA FE 00",
    "17:33:21.050 R 1CEBFF00 01 10 FF 64 00 01 01 6E",
    "17:33:21.100 R 1CEBFF00 02 00 03 01 FF FF FF FF",
];
/// The same engine with nothing wrong, in one frame.
const NO_FAULT: &str = "17:33:22.000 R 18FECA00 00 FF 00 00 00 00 FF FF";
/// Coolant temperature 90 degrees C, PGN 65262.
const COOLANT: &str = "17:33:21.200 R 18FEEE00 82 FF FF FF FF FF FF FF";

#[test]
fn faults_alert_and_values_are_in_the_store() {
    let mut p = gateways(&["bus"], &[RAW]);
    for frame in TWO_FAULTS {
        line(&mut p, 0, 1000, frame.as_bytes().to_vec());
    }
    line(&mut p, 0, 1100, COOLANT.as_bytes().to_vec());
    p.tick(ms(1100));
    let faults = |p: &Pipeline| {
        p.alerts()
            .load()
            .iter()
            .filter(|a| a.identity.kind == "engine.fault")
            .map(|a| (a.priority, a.condition, a.details.text.clone()))
            .collect::<Vec<_>>()
    };
    let raised = faults(&p);
    assert_eq!(raised.len(), 2, "{:?}", p.statuses());
    assert!(
        raised
            .iter()
            .all(|(priority, condition, _)| (*priority, *condition) == (Priority::Alarm, Active))
    );
    assert_eq!(
        raised[0].2.as_deref(),
        Some("Engine Oil Pressure (SPN 100, FMI 1)")
    );
    let key = Key::own("propulsion.engine0.temperature").expect("a path");
    let reading = p.cell().load().get(&key, ms(1100)).expect("a temperature");
    assert_eq!(reading.value, Value::Number(363.15));

    line(&mut p, 0, 2000, NO_FAULT.as_bytes().to_vec());
    p.tick(ms(2000));
    assert!(
        faults(&p)
            .iter()
            .all(|(_, condition, _)| *condition == Ended)
    );
}
