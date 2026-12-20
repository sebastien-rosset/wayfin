# ADR-0018: Routing problem model

- **Status:** Proposed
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

Option 2. The router is a pure function of a **routing problem**, in the `route` core crate:

- **Problem:** start and goal (or a set of marks and gates), departure time or window, boat
  (performance model id and version, ADR-0015; draft and air draft), weather selection (sources,
  model runs and members, ADR-0007), chart data version, safety settings set (ADR-0017), hard
  limits, soft cost terms with weights, and allowed configurations (sails, motoring rules).
- **Hard limits and soft costs are separate.** Limits (maximum wave height or true wind,
  minimum depth, no-go areas) are never traded off. The result reports which limits were binding
  and where.
- **Result:** a timed route, the time-to-go field (kept, so reverse isochrones and sensitivity
  are queries on it), the sail plan, binding limits, and the full problem it answered, so any
  result can be recomputed.
- **Batches.** Model comparison, ensembles, departure planning and fleet routing are batches of
  problems differing in one field, solved in parallel within the compute profile (ADR-0009).
- **Propagation core** is shared by forward and backward passes.

## Consequences

- Determinism: the same problem gives the same result; this is a test.
- Recorded problems from real passages become regression fixtures.
- The UI builds problems from engine state; the router never reads it.

## Revisit when

A routing method cannot be expressed as a problem of this shape (for example interactive
re-routing with a human in the loop at every step).
