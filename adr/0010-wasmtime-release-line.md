# ADR-0010: Wasmtime release line and patching

- **Status:** Proposed
- **Date:** 2026-12-20

## Context

Wasmtime published 20 security advisories on 4 December 2026, including sandbox escapes. WASI 0.3
needs Wasmtime 46 or later.

## Decision

Pin a supported Wasmtime line that includes WASI 0.3 (candidate: the 48.x line; confirm its
support status). Patch releases are applied within one week, like OS security updates, and the
plugin host stays a separate process (ADR-0005) as a second layer.
