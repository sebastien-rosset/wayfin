# ADR-0014: Core crates are pure and testable without a UI, a window or a GPU

- **Status:** Proposed
- **Date:** 2026-12-20
- **Decider:** product owner

## Context

Most of the engine is logic with no visual output: geodesy, routing, weather and tide file
parsing, the environment store, navigation state, alarms, chart portrayal rules. This code carries
the safety-critical behaviour and must be tested fast and exhaustively (unit, property, fuzz and
mutation tests) on any machine, including CI runners with no display and no GPU.

ADR-0003 keeps heads out of the engine, but it does not stop an engine crate from pulling in a
GPU or windowing library. Before this record, `chart` held both portrayal and the wgpu renderer,
so testing a portrayal rule meant building GPU code, and there was no home for precise
coordinate maths other than inside `navcore` or `route`.

## Options

1. **Convention only.** Ask contributors (and Claude) to keep UI code out of core crates. Cheap,
   but drift is silent and only found when a headless build breaks.
2. **Feature flags.** Keep GPU code in `chart` behind a `render` feature. One crate fewer, but
   `cargo test --all-features` builds GPU code and the boundary is easy to blur inside one crate.
3. **Separate crates plus a CI rule.** Split rendering into its own crate, give geodesy its own
   crate, and have CI reject any core crate that reaches UI, windowing or GPU crates, directly
   or transitively. More crates, but the boundary is mechanical.

## Decision

Option 3.

- **Core crates:** `engine-api`, `geodesy`, `navcore`, `ingest`, `chart`, `envstore`, `route`.
  Their full dependency tree (normal, build and their own dev-dependencies) contains no UI
  toolkit, windowing, GPU or browser-binding crate.
- Core crates do not depend on `chart-render`, `engine`, `head`, `plugin-host` or
  `chart-compiler`.
- **`geodesy`** holds WGS84 positions, distances and bearings, great-circle and rhumb-line legs,
  cross-track error and projections. It depends on no other workspace crate.
- **`chart`** holds the store and portrayal and outputs drawing instructions as data.
  **`chart-render`** draws them with wgpu and makes no portrayal decisions. Only `engine` may
  depend on `chart-render`.
- Core behaviour is tested in the core crate that owns it, never through a head or a rendered
  frame. Golden-image tests in `chart-render` check drawing, not portrayal rules.

## Consequences

- `tools/check-deps.py` walks the resolved dependency graph from each core crate and fails on a
  forbidden crate, printing the path that reached it. The forbidden list covers GPU and graphics
  (wgpu, naga, Vulkan, Metal, GL, Vello, Skia), windowing and UI toolkits (winit, Slint, egui,
  iced, GTK, Qt, SDL and others) and browser bindings (web-sys, wasm-bindgen).
- `check-deps.py` now runs `cargo metadata` with dependencies, so it needs the registry index.
- Every core crate can be built and tested with `cargo test -p <crate>` on a headless machine.
- The engine assembly (`engine`) is where core crates meet the renderer.
- The WebAssembly build of core crates for the web head goes through a separate binding crate,
  not through `wasm-bindgen` in the core crates themselves.

## Revisit when

A core crate needs a capability only available in a forbidden crate (for example GPU compute for
routing under ADR-0009). That goes through an optional accelerator crate outside the core, with
the CPU implementation in the core crate as the reference.
