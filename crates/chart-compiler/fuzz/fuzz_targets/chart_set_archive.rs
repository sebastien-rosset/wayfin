//! SPEC-0269, criterion 2: reading any bytes as an archive of files does not panic and holds no
//! more than asked.

#![no_main]

use chart_compiler::s100::archive::{Limits, each_file};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    const MOST: Limits = Limits {
        files: 64,
        file: 1 << 16,
        all: 1 << 18,
    };
    let _ = each_file(&mut std::io::Cursor::new(bytes), MOST, &mut |_, file| {
        assert!(file.len() <= MOST.file);
        Ok(())
    });
});
