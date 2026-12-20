# ADR-0011: Portrayal engine

- **Status:** Proposed (needs one fact checked in month 1)
- **Date:** 2026-12-20

## Context

S-101 portrayal is defined as a Lua portrayal catalogue (S-100 Part 9a). IHO now publishes S-52
Annex A:100, a presentation library for S-57 ENCs in S-100 ECDIS.

## Decision

Both paths emit one drawing-instruction layer rendered by the `chart` crate. If Annex A:100 is a
machine-readable portrayal catalogue, one embedded Lua engine renders both S-57 and S-101; if not,
S-52 look-up tables and conditional symbology are written in Rust. Lua is pinned to the version
the catalogues target (5.4), not the latest release. Rust keeps only the measured hot paths.

## Open

Is Annex A:100 machine-readable? Answer and update this record.
