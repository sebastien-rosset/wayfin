//! SPEC-0155 criterion 12: no bytes make the reader panic. The input is taken both as a file and
//! as the content of one, so that the parts behind the checksum are reached.

#![no_main]

use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use geodesy::Position;
use libfuzzer_sys::fuzz_target;
use timezones::ZoneFile;

fn used(bytes: &[u8]) {
    let Ok(file) = ZoneFile::read(bytes) else {
        return;
    };
    if let Ok(position) = Position::from_degrees(5.0, 5.0) {
        let zone = file.zone_at(position);
        for instant in [i64::MIN, -5_000_000_000, 0, 1_800_000_000, 40_000_000_000, i64::MAX] {
            let _ = file.offset(zone, instant);
            let _ = file.shown(zone, instant);
        }
    }
}

fuzz_target!(|data: &[u8]| {
    used(data);
    let mut content = b"TZFILE\x01\x00".to_vec();
    content.extend_from_slice(data);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    if encoder.write_all(&content).is_ok()
        && let Ok(packed) = encoder.finish()
    {
        used(&packed);
    }
});
