#![no_main]

use libfuzzer_sys::fuzz_target;
use s100_grid::{Dataset, Limits};

// SPEC-0260, criterion 9.
fuzz_target!(|bytes: &[u8]| {
    // Small limits, so that the fuzzer finds faults and not large allocations it was allowed.
    let limits = Limits {
        file_bytes: 1 << 20,
        points: 1 << 16,
        times: 64,
    };
    if let Ok(data) = Dataset::open_with(bytes.to_vec(), limits) {
        // Every step, as the fields an import would keep (SPEC-0261).
        data.fields().for_each(drop);
    }
});
