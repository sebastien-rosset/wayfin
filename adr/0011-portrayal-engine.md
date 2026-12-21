# ADR-0011: Portrayal engine

- **Status:** Proposed (needs one fact checked in month 1)
- **Date:** 2026-12-20

## Context

S-101 portrayal is defined as a Lua portrayal catalogue (S-100 Part 9a). IHO now publishes S-52
Annex A:100, a presentation library for S-57 ENCs in S-100 ECDIS.

## Decision

Both paths emit one drawing-instruction layer rendered by the `chart` crate. If Annex A:100 is a
machine-readable portrayal catalogue, one embedded Lua engine renders both S-57 and S-101; if not,
S-52 look-up tables and conditional symbology are written in Rust. Lua is pinned to the version
the catalogues target (5.4), not the latest release. Rust keeps only the measured hot paths.

## Open

Is Annex A:100 machine-readable? Answer and update this record.

## Catalogue licensing (issue #25)

The IHO's copyright notice on its publications (S-52 Annex A, S-100, S-101) forbids reproducing,
adapting or commercially exploiting any part without written permission, and allows reproduction
and distribution "for general information" only on a cost-recovery basis, never for profit or gain
without the Secretariat's written agreement. No separate licence was found for the portrayal
catalogue files in the registry. An MPL-2.0 repository lets anyone redistribute commercially, which
the notice does not allow for IHO material, so:

- **No IHO catalogue or presentation-library file goes into the repository or into a release
  bundle** until the IHO Secretariat has given written permission (the request is drafted in
  issue #25).
- The app fetches the catalogues from the IHO registry on first run, pinned to an edition and
  checked against a hash, and also accepts a folder the user supplies. A fetch by the user's own
  device is not a redistribution by the project. Tests and CI fetch them the same way.
- Until permission is given, the portrayal engine reads catalogues only from a path, never from
  embedded data, so either answer from the IHO needs no code change.

Not checked: the registry's own terms of use (the page did not load) and whether automated
downloads are allowed. This is a reading of the published notice, not legal advice.
