//! Any bytes as an RTZ file: nothing panics, and what is read can be written and read back.

#![no_main]

use libfuzzer_sys::fuzz_target;
use route::gpx::MAX_BYTES;
use route::rtz::{is_rtz, read, write};

fuzz_target!(|data: &[u8]| {
    let _ = is_rtz(data);
    let Ok(first) = read(data) else {
        return;
    };
    for item in first.routes {
        let text = write(&item.data);
        // Escaping can make a file longer than one that is read.
        if text.len() > MAX_BYTES {
            continue;
        }
        let second = read(text.as_bytes()).expect("what is written is read");
        assert_eq!(second.routes.len(), 1, "{:?}", second.skipped);
        assert_eq!(second.routes[0].data.points.len(), item.data.points.len());
    }
});
