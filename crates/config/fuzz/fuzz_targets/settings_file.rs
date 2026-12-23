//! A saved file and an override of any text never panic (SPEC-0076).
#![no_main]

use config::Registry;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let Ok(registry) = Registry::new(navcore::settings::DEFINITIONS.iter().copied()) else {
        return;
    };
    if let Ok(found) = config::parse_section("vessel", text) {
        let _ = registry.resolve(found.values, []);
    }
    let set = ("vessel.mmsi".to_owned(), text.to_owned());
    let _ = registry.resolve([], [set]);
});
