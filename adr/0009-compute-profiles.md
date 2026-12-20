# ADR-0009: Compute profiles and reference compute

- **Status:** Proposed
- **Date:** 2026-12-20

## Decision

- Features are tiered Core, Enhanced, Heavy. Device profiles Lite, Standard, Workstation are
  detected at first run and editable.
- Heavy jobs declare budgets (memory, CPU, GPU memory), run in a low-priority pool, pause on low
  battery or thermal throttling, show an estimate first, and may be offloaded to another engine
  on the boat network.
- Rendering requires a GPU; computation never does. Every heavy kernel has a CPU reference
  implementation; an optional wgpu compute path must agree with it in CI. GPU compute lives in an accelerator
  crate outside the core crates, used only by `engine` (ADR-0014). Route refinement and the
  route check always run on the CPU.

## Open

Default thresholds and the Heavy feature list.
