# chart-render

GPU renderer for the drawing instructions from `chart` (ADR-0012, ADR-0014).

- No portrayal decisions here: if a rule decides *what* is drawn, it belongs in `chart`.
- Only `engine` may depend on this crate.
- Render on demand only. Changes to render paths report frame-time budgets.
- Golden-image tests run headless (software adapters) and compare with approved images.
