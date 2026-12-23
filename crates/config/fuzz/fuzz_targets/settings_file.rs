//! A saved file and a saved value of any text never panic (SPEC-0076).
#![no_main]

use config::Registry;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let Ok(registry) = Registry::new(navcore::settings::DEFINITIONS.iter().copied()) else {
        return;
    };
    if let Ok(found) = config::parse_section("vessel", text) {
        let _ = registry.resolve(found.values);
    }
    let value = config::Value::Text(text.to_owned());
    let _ = registry.resolve([("vessel.mmsi".to_owned(), value)]);
});
