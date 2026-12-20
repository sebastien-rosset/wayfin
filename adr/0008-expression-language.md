# ADR-0008: Expression language for derived values and alarm rules

- **Status:** Proposed
- **Date:** 2026-12-20

## Decision

User-defined derived values and alarm rules are CEL expressions over Signal K paths, evaluated
with the `cel` crate (cel-rust, 0.14 line). CEL is typed, sandboxed and not Turing-complete, so a
user rule cannot hang the alert manager.

## Alternatives

Lua, JavaScript, a custom mini-language.
