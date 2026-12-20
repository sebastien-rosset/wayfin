# chart

Compiled chart store and portrayal (ADR-0006, ADR-0011, ADR-0014).

- Core crate: no UI, windowing or GPU dependencies. Output is drawing instructions (data), so
  portrayal is tested without a GPU.
- Mariner settings are portrayal inputs; changing them never recompiles charts.
- Navigation aids and isolated dangers are never decluttered.
- Overscale and missing coverage are always marked.
- Portrayal changes need tests against S-164 / S-64:100 data, expressed on drawing instructions.
