# ADR-0012: GPU layer wgpu

- **Status:** Proposed
- **Date:** 2026-12-20

## Decision

All rendering uses wgpu (31.x line at kickoff): Vulkan, Metal, D3D12, GLES 3.0 fallback and
WebGPU in the browser, with WGSL shaders shared by native and web heads. Hardware floor: Pi 4 /
GLES 3.0; GLES 2-only devices are unsupported. Render on demand, never in a continuous loop.
