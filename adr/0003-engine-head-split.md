# ADR-0003: Headless engine plus thin heads

- **Status:** Proposed
- **Date:** 2026-12-20

## Decision

All navigation logic lives in the engine. Heads (native app, web app, helm-display app) hold no
navigation logic and talk to the engine only through `engine-api`, in-process or over the network.

## Consequences

Enforced by `tools/check-deps.py`:

- `engine-api` depends on no workspace crate.
- `head` may depend only on `engine-api`, `engine` (to start an in-process engine) and
  `chart-render` (to draw the chart into its own surface; ADR-0014).
- No crate depends on `head`, `plugin-host` or `chart-compiler`.
- Only `chart-compiler` may depend on GDAL.

## Revisit when

A measured performance need cannot be met through the API boundary.
