# ADR-0004: UI toolkit for native heads

- **Date:** 2026-12-20; decided 2027-01-01
- **Decider:** product owner

## Context

The chart renderer uses wgpu. A toolkit that renders through wgpu embeds the chart with no copies
and keeps one language. Candidates: Slint (lead), Flutter (fallback), Qt 6.12 LTS.

## Bake-off

Same slice in each: full-screen chart surface, bottom sheet, settings list with text entry, night
mode, 200 live AIS targets. Devices: Pi 5 with 10" touch panel, mid-range Android tablet, iPad,
Windows laptop. Measured: frame time and copies per frame, touch-to-photon latency, memory and
binary size, platform reach, screen reader and 200% text, build simplicity. Slint wins ties.

## Decision

Slint 1.19, for every native head, without running the comparison: its lead candidate draws with
the same wgpu release as `chart-render`, keeps the app in Rust, and runs on every target. The map is
a texture that `chart-render` draws on the device Slint opened (SPEC-0290). Frame time and input
delay on the devices listed above are still to be measured (#1252).

- Desktop: the winit backend with the femtovg-wgpu renderer. Android: Slint's android-activity
  backend, which renders with Skia through wgpu. A phone is expected to need Vulkan for it (read
  from the toolkit, not tried).
- On Linux fontconfig is loaded when the program runs, through a feature of `fontique`, so that a
  build needs no development packages of the system.
- The app is used under Slint's royalty-free licence for desktop, mobile and web applications. It
  asks for attribution (#1253) and does not cover embedded systems.

## Revisit when

A dedicated helm display is built (the royalty-free licence does not cover it: a GPL build, a
commercial licence or a web screen), a measured device is too slow, or screen readers or text entry
on a target fall short. Flutter is the fallback.

## Licence

Slint is offered under GPL-3.0, the royalty-free licence or a commercial licence. The royalty-free
licence is compatible with ADR-0001 for the targets it covers, and `deny.toml` allows it.
