# chart-render

GPU renderer for the drawing instructions from `chart` (ADR-0012, ADR-0014).

- No portrayal decisions here: `chart` says what is drawn, as the drawing data of `engine-api`
  (SPEC-0280); this crate draws it.
- Only `cli` and `head` may depend on this crate, and `engine` as a dev-dependency for its
  conformance tests.
- The tests need a graphics adapter: on Linux, `mesa-vulkan-drivers`.
- Render on demand only. Changes to render paths report frame-time budgets.
- Golden-image tests of drawing primitives run headless (software adapters) and compare with
  approved images.
