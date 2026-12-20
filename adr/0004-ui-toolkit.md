# ADR-0004: UI toolkit for native heads

- **Status:** Proposed (decided by the month-2 bake-off)
- **Date:** 2026-12-20

## Context

The chart renderer uses wgpu. A toolkit that renders through wgpu embeds the chart with no copies
and keeps one language. Candidates: Slint (lead), Flutter (fallback), Qt 6.12 LTS.

## Bake-off

Same slice in each: full-screen chart surface, bottom sheet, settings list with text entry, night
mode, 200 live AIS targets. Devices: Pi 5 with 10" touch panel, mid-range Android tablet, iPad,
Windows laptop. Measured: frame time and copies per frame, touch-to-photon latency, memory and
binary size, platform reach, screen reader and 200% text, build simplicity. Slint wins ties.

## Decision

Pending. Record the measurements here and the choice.

## Licence note

Slint is available under GPLv3, a royalty-free licence or a commercial licence. The chosen terms
must be compatible with ADR-0001 on every target, including a dedicated Pi helm display.
