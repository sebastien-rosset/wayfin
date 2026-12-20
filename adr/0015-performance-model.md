# ADR-0015: One performance model for polars, targets and routing

- **Status:** Proposed
- **Date:** 2026-12-20
- **Decider:** product owner

## Context

Boat performance feeds weather routing, coastal routing, laylines, target speeds, dashboards,
sail charts, learned polars and start-line tools. Ideas captured so far need more than a single
speed table: polars per sail configuration (#6, #7), asymmetric port and starboard performance
(#8), sea-state corrections (#5), performance tracking and learning (#9), acceleration profiles
(#12) and competitor boats (#3). Retrofitting any of these into a "one polar per boat" model
would touch every consumer.

## Options

1. **A single polar table per boat**, extended later. Simple now; each extension changes every
   consumer's signature.
2. **One versioned performance model**, queried through one interface, where today's simple
   polar is the trivial case of a richer key. Slightly more work up front; consumers never change
   shape.

## Decision

Option 2. The performance model lives in a new core crate, `performance` (ADR-0014), created
with its first spec. It depends only on `engine-api`; `navcore` (targets) and `route` may depend
on it. Creating it adds it to `CORE` and `ALLOWED_INTERNAL` in `tools/check-deps.py`.

The model is defined as:

- **Identity.** A model has an id and immutable versions. Learned polars and calibrations create
  new versions; nothing is overwritten. A learned version is a proposal: it is used only after
  the user accepts it. Any computed result (route, layline, target) records the
  model version it used.
- **Query.** `speed(conditions, configuration) -> estimate` where conditions are true wind speed,
  **signed** true wind angle (port negative), and optional sea state (significant height, period,
  relative direction); configuration is a sail set and reef state, or motoring. The estimate
  carries boat speed, optional leeway and heel, and a confidence from 0 to 1 (1 for imported or
  measured table points, lower where the value is extrapolated or learned from few samples).
- **Configurations.** A model holds one table per configuration. A single-sail polar is one
  configuration. Symmetric polars store one side and mirror it; asymmetric polars store both.
- **Corrections** are separate, composable terms applied in a fixed order: sea state, then
  fouling or load factors. An absent term is the identity, never an error.
- **Best choice.** `best(conditions, allowed configurations)` returns the fastest configuration
  and the crossover margins, which is what sail charts and the router's sail choice use.
- **Transitions.** Sail changes, tacks and gybes have time costs per configuration pair and
  manoeuvre type. Acceleration and braking profiles are optional curves on the same model.
- **Import.** Each supported polar format maps onto this model; format quirks stay in its
  importer.

## Consequences

- The router's state includes the current configuration; a sail change is a decision with a
  cost.
- Competitor boats are just other model ids.
- Property tests: a symmetric model gives the same speed for +TWA and -TWA; between two adjacent
  table points, an interpolated speed lies between their two speeds; no query returns NaN or a
  negative speed; an absent correction leaves the speed unchanged.

## Revisit when

A use case needs performance terms that cannot be expressed as a correction (for example full
VPP computation), which would go behind the same interface as an alternative provider.
