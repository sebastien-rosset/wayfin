# ADR-0047: The boat is a Bluetooth peripheral through `ble-peripheral-rust`, on a Mac first

- **Date:** 2026-12-30
- **Decider:** product owner

## Context

The crew's watches report to the boat over Bluetooth Low Energy (SPEC-0232, #915). A Garmin app can
only connect out, so the boat's computer has to be the peripheral: offer a service, take writes and
send notifications. The maintainer wants several operating systems, macOS first. Each has its own
interface for this: Core Bluetooth, BlueZ over D-Bus, and WinRT.

## Options

1. **`ble-peripheral-rust`** 0.2.0 (MIT). One interface over all three. A link test on 2026-12-30
   ran it on a Mac with a fēnix 8: about 35 writes of 20 bytes a second, and notifications arrived.
   It is small (about 2,600 lines), young, and its last release was in December 2024. Its callbacks
   `unwrap` in places, and it brings an async runtime (`tokio`).
2. **`objc2-core-bluetooth`** on a Mac and `bluer` on Linux, called by the project's own code. No
   runtime on the Mac and every panic is in our hands, but `unsafe` code of our own (an entry in
   `tools/unsafe-allowlist.txt`), and each system written separately.
3. **`btleplug`** offers only the central role. **`blew`** is AGPL, which `deny.toml` refuses.
   **`bluster`** has had no release since 2023.

## Decision

Option 1, in the `transport` crate (ADR-0028), for macOS and Linux targets; Windows waits for
#1021. Its types and its runtime stay inside that crate: `engine` is given records and sends
confirmations, as it does lines from a serial port. Core crates do not depend on it (ADR-0014).

## Consequences

- `tools/allowed-deps.txt` lists `ble-peripheral-rust`, `tokio` for its runtime, `uuid` for the
  identifiers in its interface, and on Linux `libdbus-sys`.
- A build for Windows gets none of them until #1021.
- On Linux the crate reaches BlueZ through the D-Bus library. It is built from the source that
  `libdbus-sys` carries (its `vendored` feature) and linked into the program, so that a build needs no
  system package. That source is offered under AFL-2.1 or GPL-2.0-or-later, and is taken under
  AFL-2.1. A security fix to it arrives with a new `libdbus-sys`, not with the system's updates.
- What a watch writes is checked by the project's own reader, with a fuzz target (SPEC-0232).
- A Mac asks its user to allow Bluetooth for the program.

## Revisit when

The crate stops building with a current toolchain or system, a panic or a lost write is traced to it,
or Linux or Windows turns out to need something it cannot do.
