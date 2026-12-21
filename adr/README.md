# Architecture decision records

**Accepted** records are binding and protected: change them only by writing a new record that
supersedes them. **Proposed** records are the working assumption: follow them, and ask before
deviating. Full context for each is in `docs/plan.md`.

| ADR | Decision | Status |
| --- | --- | --- |
| [0001](0001-licence-mpl-2.0.md) | Licence: MPL-2.0 | Accepted |
| [0002](0002-core-language-rust.md) | Core language: Rust | Proposed |
| [0003](0003-engine-head-split.md) | Headless engine plus thin heads | Proposed |
| [0004](0004-ui-toolkit.md) | UI toolkit: Slint, pending bake-off | Proposed |
| [0005](0005-plugin-interface.md) | Plugins: WASI 0.3 components in a separate host process | Proposed |
| [0006](0006-chart-store.md) | Compiled chart store in SQLite | Proposed |
| [0007](0007-environment-store.md) | Environment store and time model | Proposed |
| [0008](0008-expression-language.md) | CEL for derived values and alarm rules | Proposed |
| [0009](0009-compute-profiles.md) | Compute profiles and CPU-reference compute | Proposed |
| [0010](0010-wasmtime-release-line.md) | Wasmtime release line and patching | Proposed |
| [0011](0011-portrayal-engine.md) | One portrayal engine for S-57 and S-101 | Proposed |
| [0012](0012-gpu-layer-wgpu.md) | GPU layer: wgpu | Proposed |
| [0013](0013-data-model-signal-k.md) | Internal data model: Signal K paths, SI units | Proposed |
| [0014](0014-pure-core-crates.md) | Core crates are pure: no UI, windowing, GPU or browser code | Accepted |
| [0015](0015-performance-model.md) | One performance model for polars, targets and routing | Accepted |
| [0016](0016-history-store.md) | History store, raw recording and high-rate data | Accepted |
| [0017](0017-conditional-safety-settings.md) | Safety settings that change with conditions | Accepted |
| [0018](0018-routing-problem-model.md) | Routing problem model | Accepted |
| [0019](0019-s100-gridded-import.md) | Importing S-102, S-104 and S-111 (HDF5) | Accepted |
| [0020](0020-multiscale-routing.md) | Multi-scale routing from dock to dock | Accepted |
| [0021](0021-routing-profiles.md) | Named routing profiles | Accepted |
| [0022](0022-geodesy-library.md) | Geodesy library and property-test framework | Accepted |
| [0023](0023-fuzzing-and-benchmarks.md) | Fuzzing and benchmark tooling | Accepted |
| [0024](0024-mise-tool-and-task-runner.md) | mise for tool versions and tasks | Accepted |

Ideas that shaped these records are GitHub issues labelled `idea`; `arch-now` marks the ones that
affect a data model or interface the basics define now.
