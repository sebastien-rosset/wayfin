# ADR-0053: Chart pictures are drawn with wgpu, by the renderer the screen will use

- **Date:** 2026-12-31
- **Decider:** product owner
- **Amends:** ADR-0052 (who draws a picture), ADR-0014 (who may use `chart-render`)

## Context

ADR-0052 draws headless chart pictures with a small rasteriser of our own in `chart`, and reopens
that choice if our code would grow into a drawing library. It is about to: pictures need text and
area patterns, and everything drawn there would be written again for the screen in `chart-render`
(ADR-0012).

ADR-0052 also rules out wgpu without a window because build machines have no graphics adapter.
That is not so where Mesa is installed: its software driver (lavapipe, llvmpipe) is an adapter that
runs on the CPU. A trial in a container without a GPU drew 20,000 triangles with 4x multisampling
and 300 text labels at 1408 by 2112 pixels in about 90 ms (185 ms with a cold shader cache), with
the same pixels on three runs.

## Options

To draw text in a picture:

1. **wgpu without a window**, with `glyphon` for text. One renderer for pictures and screens. A
   machine that draws a picture needs a graphics adapter or Mesa, and the program that draws is
   larger.
2. **A font rasteriser in our own canvas.** Small, needs no adapter and gives the same pixels
   everywhere, but text, patterns and line styles are built a second time for the screen.
3. **`tiny-skia` and a font rasteriser.** Better drawing on the CPU, but it needs the same boundary
   change as option 1 would and still leaves two renderers.

## Decision

Option 1.

- `chart` decides what is drawn and outputs it as data (ADR-0014). It draws no pixels.
- `chart-render` draws that data with wgpu, into a texture for a picture and later into a head's
  surface. Text is drawn with `glyphon`, from a font that is committed with its licence, never from
  the fonts of the machine.
- The engine still builds with no GPU crate (ADR-0003). It gives a client the drawing data through
  `engine-api`; the client that wants a picture draws it. This is the separate client of ADR-0014:
  `cli` may depend on `chart-render`, behind a feature, on by default, so that a server without
  graphics can be built without it.
- The rasteriser and PNG drawing of ADR-0052 in `chart` are removed once `chart-render` draws what
  they drew. Until then they stay, and nothing new that only they would draw is added to them.
- Where no adapter is found, asking for a picture is an error that says so.

## Consequences

- `tools/check-deps.py` allows `cli` to depend on `chart-render`. `engine` and the core crates do
  not change.
- `wgpu`, `glyphon` and what else the renderer needs go into `tools/allowed-deps.txt` with the code.
- Tests that read pixels move to `chart-render` and need an adapter. On Linux that is Mesa's
  software driver, which CI must install. `.github/workflows/ci.yml` is protected, so that step
  needs the maintainer.
- Pixels differ between GPUs and drivers. Tests read colours at places chosen to be clear of edges,
  and compare whole images on the software driver only, with a tolerance.
- What a picture shows is tested in `chart` on the drawing data, which needs no adapter.

## Revisit when

A machine that must draw pictures can run neither a GPU driver nor Mesa, or the software driver
makes the tests too slow or unsteady in CI.
