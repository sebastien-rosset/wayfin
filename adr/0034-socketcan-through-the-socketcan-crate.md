# ADR-0034: SocketCAN is read through the `socketcan` crate

- **Date:** 2026-12-24
- **Decider:** product owner

## Context

A Linux boat computer with a CAN adapter or HAT has the NMEA 2000 bus as a network interface (`can0`). Today
it is read only by piping `candump` to the engine or to a file. Reading the interface needs a raw CAN socket,
which the standard library does not have. That takes either a dependency or `unsafe` code of our own, and
`unsafe` is denied outside `tools/unsafe-allowlist.txt`, which is empty.

## Options

1. **The `socketcan` crate** (4.0.0, MIT, last released September 2026), default features off. A safe
   interface: open by interface name, read a frame with a timeout. No `unsafe` of ours. It brings 13 more
   crates into a Linux build (`libc`, `nix`, `socket2`, `bitflags`, `embedded-can`, `thiserror` and others,
   not counting macro helpers), some of them already in the workspace's tree. `cargo deny check` passes for them
   with this repository's `deny.toml` (checked 2026-12-24).
2. **`libc` and our own socket code.** One crate. About a hundred lines with `unsafe` blocks (socket,
   interface index, bind, read, timeout), so `transport` would be the first crate on the unsafe allowlist, and
   we would keep the kernel's structure layouts right ourselves.
3. **`socket2` or `nix` directly.** Fewer crates than option 1, but neither gives a CAN address in a safe
   call, so some `unsafe` stays with us.
4. **No socket: the user runs `candump` and serves its output.** No code, one more program to install and
   keep running, and no way for the engine to say that the interface is down.

## Decision

Option 1. `socketcan` is used only by `transport`, only on Linux (a target dependency, so other platforms
do not build it), with default features off (no netlink, no dump reader, no async runtime). It is added to
`tools/allowed-deps.txt` with the code that uses it. On other platforms a SocketCAN connection is refused
with a message that says so. It is the same choice as ADR-0028 made for serial ports: a crate over
per-platform `unsafe` of our own.

## Consequences

- The engine only reads from the socket. Sending to the bus needs its own spec and safety review (#74),
  whatever the crate can do.
- A test against a virtual interface (`vcan`) needs a kernel module and the right to create it, so it runs
  only where one exists; what turns a frame into the engine's input is pure and tested everywhere.

## Revisit when

The crate is no longer maintained, or the engine needs what it does not offer (CAN FD is not used by NMEA
2000). Option 2 is the way out, behind the same `Endpoint` trait.
