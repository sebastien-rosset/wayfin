# chart

Compiled chart store, portrayal and renderer (ADR-0006, ADR-0011, ADR-0012).

- Mariner settings are shader inputs; changing them never recompiles charts.
- Navigation aids and isolated dangers are never decluttered.
- Overscale and missing coverage are always marked.
- Render on demand only. Changes to render paths report frame-time budgets.
- Portrayal changes need golden-image tests against S-164 / S-64:100 data.
