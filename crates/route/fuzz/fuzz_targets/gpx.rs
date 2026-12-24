//! Any bytes as a GPX file: nothing panics, and what is read can be written and read back.

#![no_main]

use libfuzzer_sys::fuzz_target;
use route::gpx::{MAX_BYTES, read, write};

fuzz_target!(|data: &[u8]| {
    let Ok(first) = read(data) else {
        return;
    };
    let text = write(&first.waypoints, &first.routes);
    // Escaping can make a file longer than one that is read.
    if text.len() > MAX_BYTES {
        return;
    }
    let second = read(text.as_bytes()).expect("what is written is read");
    assert_eq!(second.waypoints, first.waypoints);
    assert_eq!(second.routes, first.routes);
});
