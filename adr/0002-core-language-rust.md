# ADR-0002: Core language Rust

- **Status:** Proposed
- **Date:** 2026-12-20

## Context

Chart files, NMEA, AIS and plugins are untrusted input. Targets include aarch64 Linux, Android and
iOS. Alternatives considered: C++23, Go.

## Decision

The engine and native head are written in Rust (edition 2024), toolchain pinned in
`rust-toolchain.toml` and updated each stable release. Async I/O on tokio (1.51 LTS line).

## Consequences

`unsafe` is denied workspace-wide; crates needing it are listed in `tools/unsafe-allowlist.txt`.

## Revisit when

Never for the engine; a head may use another language if ADR-0004 selects one.
