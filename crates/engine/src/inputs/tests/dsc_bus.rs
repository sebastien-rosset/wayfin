//! SPEC-0109 and SPEC-0164 criterion 8: a DSC call received by a radio on the NMEA 2000 bus.

use engine_api::Condition;
use ingest::n2k::pgn::{FieldValue, Value, definitions, encode};

use super::*;

/// PGN 129808 of a sinking vessel, MMSI 338040079, as an Actisense ASCII line.
fn distress() -> Vec<u8> {
    let definition = definitions(129_808)
        .iter()
        .find(|d| d.id == "dscDistressCallInformation")
        .expect("the definition");
    let field = |id, value| FieldValue {
        id,
        repetition: 0,
        inner: 0,
        value,
    };
    let values = [
        field("dscFormat", Value::Code(112)),
        field("dscCategory", Value::Code(112)),
        field("dscMessageAddress", Value::Code(3_380_400_790)),
        field("natureOfDistress", Value::Code(105)),
        field(
            "latitudeOfVesselReported",
            Value::Number(42.5_f64.to_radians()),
        ),
        field(
            "longitudeOfVesselReported",
            Value::Number((-83.2_f64).to_radians()),
        ),
        field("mmsiOfShipInDistress", Value::Code(0)),
    ];
    let data = encode(definition, &values).expect("encoded");
    let hex: String = data.iter().map(|byte| format!("{byte:02X}")).collect();
    format!("A173321.107 23FF4 {:05X} {hex}", 129_808).into_bytes()
}

#[test]
fn a_distress_call_from_the_bus_is_an_emergency() {
    let mut p = gateways(&["bus"], &[ACTISENSE]);
    line(&mut p, 0, 1000, distress());
    p.tick(ms(1000));
    line(&mut p, 0, 2000, distress());
    p.tick(ms(2000));
    let list = p.alerts().load();
    let calls: Vec<_> = list
        .iter()
        .filter(|alert| alert.identity.kind == "dsc.distress")
        .collect();
    assert_eq!(calls.len(), 1, "{:?}", p.statuses());
    assert_eq!(calls[0].condition, Condition::Active);
    let position = calls[0].details.position.expect("a position");
    assert!((position.latitude_degrees() - 42.5).abs() < 0.001);
    assert!((position.longitude_degrees() + 83.2).abs() < 0.001);
}
