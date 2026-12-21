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
the notice does not allow for IHO material.

Decision (2026-12-20): the project is far from a working prototype, so the IHO is not asked yet.

- While the repository is **private**, the catalogues and symbols may be kept in
  `third-party-data/iho/`, outside the licence of the rest of the repository. No release bundle
  includes them.
- **Before the repository or any release is made public**, this is revisited (issue #40): ask the
  IHO Secretariat (the draft request is in the comments of issue #25), or replace the files with a
  first-run fetch from the IHO registry (a fetch by the user's own device is not a redistribution
  by the project), and remove them from the history.
- The portrayal engine reads catalogues only from a path, never from embedded data, so either
  answer from the IHO needs no code change.

Not checked: the registry's own terms of use (the page did not load) and whether automated
downloads are allowed. This is a reading of the published notice, not legal advice.
