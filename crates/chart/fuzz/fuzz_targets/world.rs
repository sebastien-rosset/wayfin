//! SPEC-0286, criterion 2: reading a world map does not panic.
#![no_main]

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    if let Ok(world) = chart::world::World::open(bytes.to_vec()) {
        let _ = world.check();
    }
});
