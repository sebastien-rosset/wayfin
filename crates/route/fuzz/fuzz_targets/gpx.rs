//! Any bytes as a GPX file: nothing panics, and what is read can be written and read back.

#![no_main]

use libfuzzer_sys::fuzz_target;
use route::gpx::{MAX_BYTES, read, write};
use route::margins::{decode, encode};

fuzz_target!(|data: &[u8]| {
    // The margins of a leg as a store keeps them.
    if let Some(kept) = std::str::from_utf8(data).ok().and_then(decode) {
        assert_eq!(decode(&encode(&kept)), Some(kept));
    }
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
