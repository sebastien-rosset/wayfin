# chart-render

GPU renderer for the drawing instructions from `chart` (ADR-0012, ADR-0014).

- No portrayal decisions here: rules are defined in `chart`; this crate evaluates them on the GPU
  with mariner settings as uniforms, and must match `chart`'s CPU evaluator (equivalence test).
- Only `head` may depend on this crate, and `engine` as a dev-dependency for its conformance tests.
- Render on demand only. Changes to render paths report frame-time budgets.
- Golden-image tests of drawing primitives run headless (software adapters) and compare with
  approved images.
