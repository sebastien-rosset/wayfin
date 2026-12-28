# ADR-0018: Routing problem model

- **Date:** 2026-12-20
- **Decider:** product owner

## Context

The weather and coastal routers will be asked many related questions: one route, the same route
per model or ensemble member (#2), per departure time, for competitor boats (#3), backward from
the finish and with sensitivity (#4), with hard sea-state limits (#5) and sail choice (#6). If the
router reads global state (own ship, "the" forecast, current settings), each of these becomes a
special case.

## Options

1. **Router reads global engine state.** Quick for the first route; every variant needs plumbing.
2. **Router solves explicit, self-contained problems.** A problem is data; variants are sets of
   problems.

## Decision

Option 2. The router, in the `route` core crate, is a pure function of a **routing problem**.

### Problem

- Start and goal, optionally with waypoints the route must pass. The timing is a departure time or
  window, an arrival time, or none, when the route must hold at any time it might be sailed
  (SPEC-0197).
- Boat: performance model id and version (ADR-0015), length, beam, draft, air draft. Whether it
  is sailing or motoring is decided per leg by the router (it changes which traffic rules apply).
- Weather selection: sources, model runs and ensemble members, as dataset ids (ADR-0007).
- Chart data: the compiled chart set and its version.
- **Routing profile** (ADR-0021): a profile version chosen by the user, with any
  per-computation overrides the user made. It carries clearances, condition overrides, limits,
  costs, boat use and the accuracy target. Plus assumptions for conditions the router cannot compute ahead (expected
  visibility, crew mode by time). Conditions are evaluated per leg at the time the boat would be
  there (darkness from position and time, heavy weather from the forecast), so each leg is
  checked against the margins active on it (ADR-0020).
- Values from AI, plugin or CEL sources may only tighten the profile's limits and settings
  (ADR-0020). The router chooses its own resolution from the profile's accuracy target.
- Optionally a **race course**: marks with the side to leave them on, gates, lines and keep-out
  areas, in order (ADR-0020).

### Who builds it

- **The engine builds problems** from its state (own ship, active settings, loaded forecasts) and
  exposes them through `engine-api`. Heads display and edit a problem's parameters and submit it;
  they never assemble one from navigation data (ADR-0003).

### Result

- A timed route, the time-to-go field (kept, so reverse isochrones and sensitivity are queries
  on it), the sail plan, the limits that were binding and where, and the full problem it answered.
- Per leg: the chart sources used, the profile version and condition sets in effect, and any flags (low
  data quality, visual rounding, overridden areas). The estimated accuracy of the arrival time.
- The route is shown as valid only after the engine route check under each leg's effective
  settings (ADR-0020).
- **Hard limits are never relaxed.** If no route meets them, the result says so and names the
  limits and places that block it. Relaxing a limit is a user action that creates a new problem.
- **Recomputation.** A result can be recomputed while the data it names is still stored. Results
  record dataset and chart versions; when one is no longer available, the result says it cannot
  be recomputed rather than silently using newer data. Keeping old forecasts and chart versions
  for a passage is the stores' choice (ADR-0006, ADR-0007), not the router's.

### Batches and propagation

- Model comparison, ensembles, departure planning and fleet routing are batches of problems
  differing in one field, solved in parallel within the compute profile (ADR-0009).
- Forward and backward passes share one propagation core.

## Consequences

- Determinism: the same problem and the same data give the same result; this is a test.
- Recorded problems from real passages become regression fixtures.

## Revisit when

A routing method cannot be expressed as a problem of this shape (for example interactive
re-routing with a human in the loop at every step).
