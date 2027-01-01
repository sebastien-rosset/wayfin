# chart

Compiled chart store and portrayal (ADR-0006, ADR-0011, ADR-0014).

- `portray` runs the IHO rules in Lua and says what a picture holds (SPEC-0270, SPEC-0272, SPEC-0273, SPEC-0274, SPEC-0275, SPEC-0276, SPEC-0277, SPEC-0278, SPEC-0279, SPEC-0299, ADR-0052, ADR-0053); `chart-render` draws it. The rules
  come from a directory the caller names, never from embedded data.
- Core crate: no UI, windowing, GPU or browser dependencies. Output is drawing instructions
  (data), so portrayal is tested without a GPU.
- Styling that depends on mariner settings is a parameterised style rule in the instructions.
  Each rule has a CPU evaluator here, which is the reference; `chart-render` evaluates the same
  rule with the settings as shader uniforms. Changing settings never recompiles charts.
- Navigation aids and isolated dangers are never decluttered.
- Overscale and missing coverage are always marked.
- Portrayal changes need rule tests here against S-164 / S-64:100 data. End-to-end image
  conformance runs in `engine` integration tests.
