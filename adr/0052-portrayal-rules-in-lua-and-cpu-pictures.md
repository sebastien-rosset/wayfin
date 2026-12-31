# ADR-0052: The IHO portrayal rules run in Lua 5.4 through `mlua`; pictures are drawn on the CPU

- **Date:** 2026-12-31
- **Decider:** product owner
- **Amended by:** ADR-0053 (pictures are drawn with wgpu)

## Context

ADR-0011 wants one embedded Lua engine to run the IHO portrayal catalogue, and leaves open whether
it serves S-57 too. The chart model is now S-101 for both (SPEC-0202), so the S-101 catalogue can be
tried on every cell. Nothing draws a chart yet. To judge the rules, someone has to see a picture, and
a test has to read its pixels on a build machine that has no GPU.

## Options

To run the rules:

1. **`mlua`** with Lua 5.4 built from source (MIT). The catalogue is written for S-100's Lua and
   runs on 5.4, the version ADR-0011 pins.
2. **A Lua interpreter written in Rust.** None is complete enough to trust with 215 rule files.
3. **Our own rules in Rust.** ADR-0011's other branch; it loses the IHO's updates.

To draw a picture:

1. **Our own small rasteriser and PNG writer**: polygons filled, lines stroked, compressed with
   `flate2`. No new crate, and the same pixels on every machine. It draws no more than it is taught.
2. **`tiny-skia`** (BSD-3-Clause, Rust only, CPU). Far more complete, but `tools/check-deps.py` counts
   it as a drawing library that the core crates and the engine may not use.
3. **wgpu without a window.** The screen renderer of ADR-0012, but it needs a graphics adapter,
   which the build machines do not have.
4. **SVG text.** No dependency, but a test cannot read a pixel from it.

## Decision

- `mlua` with vendored Lua 5.4, used by the `chart` crate only.
- The catalogue is read from a directory that the caller names (ADR-0011: never embedded). The
  interpreter has no `io`, `os`, `package` or `debug` library, loads rules from that directory only,
  and is stopped at a limit of memory and of instructions.
- The rules need the value types and bindings of the S-101 Feature Catalogue. A table of codes, types
  and multiplicities is generated from it by `tools/gen_s101_types.py` and committed, as the allowed
  values already are (SPEC-0202). The catalogue file itself is not committed.
- Headless pictures are drawn by our own code in the `chart` crate. It is for pictures without a
  screen and as a reference for tests. It is an exception to ADR-0012's "all rendering uses wgpu";
  screens are still drawn by `chart-render` with wgpu.

## Consequences

- `chart`, and so every crate that uses it, builds C code (Lua). Android and iOS builds compile it.
- `tools/allowed-deps.txt` gets `mlua` with the code that uses it.
- A new edition of the catalogue means running the generator again.
- Symbols and text are much more to draw than areas and lines. If our own code would grow into a
  drawing library, this decision is taken again.

## Revisit when

The rules are too slow for a screen or need what the model cannot give (then ADR-0011's choice of
engine is taken up), or `chart-render` can draw pictures on every build machine.
