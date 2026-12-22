//! SPEC-0030 criterion 11: the allowlist text of the TCP server never panics, and what it accepts
//! decides every address without panicking. Run with `cargo +nightly fuzz run allowlist_parse` from
//! `crates/transport` (see ADR-0023).

#![no_main]

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use libfuzzer_sys::fuzz_target;
use transport::tcp::server::parse_allowlist;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(allowlist) = parse_allowlist(text) {
        // A list that was accepted answers for any address, of either family.
        let _ = allowlist.allows(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let _ = allowlist.allows(IpAddr::V6(Ipv6Addr::LOCALHOST));
        let _ = allowlist.allows(IpAddr::V4(Ipv4Addr::new(255, 255, 255, 255)));
        let _ = allowlist.allows(IpAddr::V6(Ipv6Addr::UNSPECIFIED));
    }
});
