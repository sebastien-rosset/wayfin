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
public interface. Positions that are not finite are handled before they are given to it, and so are
crossing constraints, which also bounds how many there can be. The crossings that rounding makes
after that are left to `spade` to split.

`spade` 2.15.1 panics, loops or moves constraints when it splits them
([#152](https://github.com/Stoeoef/spade/issues/152),
[#161](https://github.com/Stoeoef/spade/issues/161),
[#162](https://github.com/Stoeoef/spade/issues/162),
[#164](https://github.com/Stoeoef/spade/issues/164)). Until a release has the fixes, the project
builds a fork that has them, pinned to one commit, and `deny.toml` allows that one git source.

## Consequences

- `tools/allowed-deps.txt` lists `spade`. Its own dependencies are checked by `deny.toml`.
- The mesh builder gets a fuzz target, since chart geometry is external input.

## Revisit when

A `spade` release has the fixes: go back to crates.io. Or it panics on real chart geometry and cannot
be fixed, or it stops being maintained.
