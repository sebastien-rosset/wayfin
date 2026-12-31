# ADR-0014: Core crates are pure: no UI, windowing, GPU or browser code

- **Date:** 2026-12-20; who may use the renderer changed 2026-12-23 (ADR-0003)
- **Decider:** product owner
- **Amends:** ADR-0003, ADR-0006, ADR-0009
- **Amended by:** ADR-0053 (`cli` may draw with `chart-render`)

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
   crate, and have CI reject any core crate that reaches UI, windowing, GPU or browser crates.
   More crates, but the boundary is mechanical.

## Decision

Option 3.

### Core crates

- **Core crates:** `engine-api`, `geodesy`, `navcore`, `ingest`, `chart`, `envstore`, `route`, and
  any later crate added to `CORE` in `tools/check-deps.py`.
- On every native target, with all of the crate's features on, a core crate's dependency tree
  (normal, build and its own dev-dependencies) contains no GPU, graphics, windowing or UI toolkit
  crate.
- Core crates never depend directly on browser bindings (`wasm-bindgen`, `web-sys`, `js-sys`).
  Ordinary crates may still pull these in on wasm32 only (time zones, random numbers); that is
  allowed. The web build of the core goes through a separate binding crate.
- Core crates do not depend on `chart-render`, `engine`, `head`, `plugin-host` or
  `chart-compiler`.
- **`geodesy`** holds WGS84 positions, distances and bearings, great-circle and rhumb-line legs,
  cross-track error and projections. It depends on no other workspace crate.
- Core behaviour is tested in the core crate that owns it, never through a head or a rendered
  frame.

### Portrayal and rendering (amends ADR-0006)

- **`chart`** decides what is drawn and how it is styled. It outputs drawing instructions as
  data. Styling that depends on mariner settings (safety depth and contours, two- or four-shade
  depths, display category, palette) is expressed in those instructions as **parameterised style
  rules**: for example, a depth area carries DRVAL1 and DRVAL2 and a rule that picks its colour
  from the safety settings. `chart` owns each rule and a CPU evaluator for it, which is the
  reference and is what portrayal tests exercise.
- **`chart-render`** evaluates the same rules on the GPU, with mariner settings as shader
  uniforms, as ADR-0006 intends. Changing a setting still restyles within one frame and never
  recompiles a chart, so the render budget in `goals/budgets.toml` is unchanged. The renderer adds
  no rules of its own.
- An equivalence test renders a grid of rule inputs on a software adapter and compares each result
  with the CPU evaluator.

### Who may use the renderer (amends ADR-0003)

- The renderer is a display component, not navigation logic. `head` (to draw into its own surface
  with no copies, ADR-0004) may depend on `chart-render`, and `engine` only as a dev-dependency, for
  the conformance tests below. Offscreen rendering for remote heads, when it is needed, is a client
  crate of its own, so that the engine builds with no GPU crate (ADR-0003). The web head's binding
  crate will be added to that list when it is created.
- Heads still get all navigation data only through `engine-api`.

### Conformance

- End-to-end portrayal conformance (S-164 and S-64:100 test data compiled, portrayed, rendered
  on a software adapter and compared with approved images) runs as integration tests in `engine`,
  where compiler, portrayal and renderer meet. It measures the conformance pass rate in
  `goals/budgets.toml`.
- Golden-image tests in `chart-render` check drawing primitives; rule tests in `chart` check
  portrayal decisions.

### GPU compute (amends ADR-0009)

- The optional wgpu compute path of ADR-0009 lives in its own accelerator crate (for example
  `route-gpu`), outside the core. Only `engine` may depend on it, behind a feature that is off by default (ADR-0003). The CPU implementation in the
  core crate is the reference, and CI checks that the two agree.

## Consequences

- `tools/check-deps.py` runs `cargo tree` for each core crate on each native target with all
  features on, and fails on a forbidden crate, printing the path that reached it. Workspace crates
  are recognised by path, not by name, so an external crate cannot stand in for one.
- The check needs a current `Cargo.lock` and downloaded dependency manifests (`cargo fetch`). It
  never rewrites `Cargo.lock`.
- The checker has fixture tests in `tools/tests/`.
- Every core crate can be built and tested with `cargo test -p <crate>` on a headless machine.

## Revisit when

A core crate needs a capability that only a forbidden crate provides, or the parameterised style
rules cannot express a portrayal rule without logic in the renderer.
