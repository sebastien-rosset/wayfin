# ADR-0041: The routing mesh is triangulated by `spade`

- **Date:** 2026-12-28
- **Decider:** product owner

## Context

The router (ADR-0020) moves through constrained water over a navigable mesh: a constrained Delaunay
triangulation of land and depth-area boundaries. Those boundaries are long, share vertices, lie
along each other and sometimes cross, so the triangulation needs exact orientation tests and care
with degenerate input.

## Options

1. **Write our own.** No dependency; robust constrained Delaunay triangulation is a long and
   error-prone piece of work.
2. **`spade`**, pure Rust, MIT or Apache-2.0, with constrained Delaunay triangulation, robust
   predicates and splitting of crossing constraints. The routing prototype used it (#709): 5.9 M
   triangles for all 183 NOAA cells in 3.7 s.
3. **`cdt`** or **`earcutr`**: smaller; `earcutr` has no Delaunay property, so its thin triangles
   make poor routes.

## Decision

Option 2. Only the `chart` crate depends on `spade`, and its types do not appear in that crate's
public interface. Input that could make it panic (positions that are not finite, constraints that
cross) is handled before it is given.

## Consequences

- `tools/allowed-deps.txt` lists `spade`. Its own dependencies are checked by `deny.toml`.
- The mesh builder gets a fuzz target, since chart geometry is external input.

## Revisit when

It panics on real chart geometry and cannot be fixed upstream, or it stops being maintained.
