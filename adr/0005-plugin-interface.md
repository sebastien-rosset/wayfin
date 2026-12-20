# ADR-0005: Plugin interface

- **Status:** Proposed
- **Date:** 2026-12-20

## Decision

- Plugins are WebAssembly components on WASI 0.3 (target `wasm32-wasip3`), with interfaces in
  WIT under `wit/`, versioned semantically. Sensor subscriptions use native `stream<T>`.
- Plugins run in a separate low-privilege host process (`plugin-host`) that reads engine
  snapshots through shared memory. Capabilities are declared and approved at install.
- Plugins contribute map layers and UI declaratively; the engine and heads draw them.
- Native providers (closed code, unusual hardware) run as separate processes over a local socket.
- Move to WASI 1.0 when it ships.

## Consequences

Files under `wit/` are protected; changes need a record. Existing OpenCPN C++ plugins are not
loaded; key ones are ported or replaced natively.
