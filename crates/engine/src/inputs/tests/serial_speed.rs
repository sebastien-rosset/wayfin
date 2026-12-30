//! SPEC-0025, criterion 18: how a serial port of a gateway is opened.

use transport::{BaudMode, Config, Framing};

use super::*;
use crate::inputs::serial_config;

#[test]
fn a_serial_gateway_without_a_speed_has_it_detected_for_its_format() {
    let found = |format| serial_config(format, Baud::Auto);
    for (format, framing) in [
        (GatewayFormat::YachtDevicesRaw, Framing::Text),
        (GatewayFormat::ActisenseBinary, Framing::ActisenseBinary),
    ] {
        let config = found(Some(format));
        assert_eq!(config.baud, BaudMode::Auto { hint: None });
        assert_eq!(config.detector.expects, Some(format));
        assert_eq!(config.framing, framing);
    }
    assert_eq!(found(None), Config::serial(BaudMode::Auto { hint: None }));
    let fixed = serial_config(Some(GatewayFormat::Ikonvert), Baud::Fixed(230_400));
    assert_eq!(fixed.baud, BaudMode::Fixed(230_400));
}
