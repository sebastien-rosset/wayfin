//! SPEC-0155 criterion 16: the engine reads what the builder writes. `tools/tests` makes sure that
//! the fixture is what the builder writes now.

#![allow(clippy::expect_used)]

use geodesy::Position;
use timezones::ZoneFile;

#[test]
fn what_the_builder_writes_is_read() {
    let file = ZoneFile::read(include_bytes!("data/tiny.tzf")).expect("it reads");
    assert_eq!(file.made(), 1000);
    assert_eq!(file.rules_release(), "2026z");
    assert_eq!(file.map_release(), "2026y");
    let at = |latitude, longitude| {
        file.zone_at(Position::from_degrees(latitude, longitude).expect("position"))
    };
    assert_eq!(at(2.0, 2.0), "Test/East");
    // In the hole of the first, inside the second.
    assert_eq!(at(5.0, 5.0), "Test/Island");
    assert_eq!(at(2.0, 20.0), "Etc/GMT-1");
    assert_eq!(file.offset("Test/East", 0), Some(7200));
    assert_eq!(file.offset("Test/Island", 0), Some(10_800));
    assert_eq!(file.offset("Test/Alias", 0), Some(7200));
}
