//! SPEC-0081, criterion 11: the bus devices in the pipeline.

use super::*;

/// The Actisense ASCII line of a PGN 126996 from address 0x23 with this model identifier.
fn product(model: &str) -> Vec<u8> {
    let mut data = vec![0x34, 0x08, 0x01, 0x00];
    for text in [model, "1.0", "A", "123"] {
        let mut field = text.as_bytes().to_vec();
        field.resize(32, 0xff);
        data.extend(field);
    }
    data.extend([1, 2]);
    let hex: String = data.iter().map(|b| format!("{b:02X}")).collect();
    format!("A173321.107 23FF6 1F014 {hex}").into_bytes()
}

#[test]
fn a_device_that_says_what_it_is_is_published_with_its_sources_start() {
    let mut p = gateways(&["n2k"], &[ACTISENSE]);
    line(&mut p, 0, 1000, product("GPS 19x"));
    p.tick(ms(1000));
    let devices = p.devices().load();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].device.as_str(), "nmea2000:n2k:35");
    assert_eq!(devices[0].product, "GPS 19x");
    assert_eq!(devices[0].serial.as_deref(), Some("123"));
}
