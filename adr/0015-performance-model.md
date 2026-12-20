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

Option 2. The performance model lives in a core crate (ADR-0014) and is defined as:

- **Identity.** A model has an id and immutable versions. Learned polars and calibrations create
  new versions; nothing is overwritten. Any computed result (route, layline, target) records the
  model version it used.
- **Query.** `speed(conditions, configuration) -> estimate` where conditions are true wind speed,
  **signed** true wind angle (port negative), and optional sea state (significant height, period,
  relative direction); configuration is a sail set and reef state, or motoring. The estimate
  carries boat speed, optional leeway and heel, and a confidence.
- **Configurations.** A model holds one table per configuration. A single-sail polar is one
  configuration. Symmetric polars store one side and mirror it; asymmetric polars store both.
- **Corrections** are separate, composable terms applied in a fixed order: sea state, then
  fouling or load factors. An absent term is the identity, never an error.
- **Best choice.** `best(conditions, allowed configurations)` returns the fastest configuration
  and the crossover margins, which is what sail charts and the router's sail choice use.
- **Transitions.** Sail changes, tacks and gybes have time costs per configuration pair and
  manoeuvre type. Acceleration and braking profiles are optional curves on the same model.
- **Import.** ORC, Expedition and CSV formats map onto this model; format quirks stay in the
  importers.

## Consequences

- The router's state includes the current configuration; a sail change is a decision with a
  cost.
- Competitor boats are just other model ids.
- Property tests: mirroring a symmetric model is exact; interpolation is monotone between table
  points where the table is; no query returns NaN or a negative speed.

## Revisit when

A use case needs performance terms that cannot be expressed as a correction (for example full
VPP computation), which would go behind the same interface as an alternative provider.
