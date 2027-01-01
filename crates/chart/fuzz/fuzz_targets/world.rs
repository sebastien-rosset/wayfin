//! SPEC-0286, criterion 2: reading a world map does not panic.
#![no_main]

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    if let Ok(world) = chart::world::World::open(bytes.to_vec()) {
        let _ = world.check();
        let all = engine_api::Area {
            south: -90.0,
            north: 90.0,
            west: -180.0,
            east: 180.0,
        };
        for level in 0..engine_api::WORLD_MAP_LEVELS {
            let _ = world.read(&all, level);
        }
    }
});
