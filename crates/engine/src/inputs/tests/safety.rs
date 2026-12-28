//! SPEC-0184, criterion 1: a safety text on the wire becomes a caution.

use super::*;

#[test]
fn a_type_14_message_raises_a_caution() {
    let mut p = pipeline(&["ais"]);
    line(
        &mut p,
        0,
        100,
        ais("AIVDM,1,1,,A,>39>Jh@9DuV04A8TI@,2").into_bytes(),
    );
    p.tick(ms(200));
    let alerts = p.alerts().load();
    let found: Vec<_> = alerts
        .iter()
        .filter(|a| a.identity.kind == "ais.safety-text")
        .collect();
    assert_eq!(found.len(), 1, "{alerts:?}");
    assert_eq!(found[0].details.text.as_deref(), Some("BUOY ADRIFT"));
}
