# ADR-0001: Licence MPL-2.0

- **Status:** Accepted
- **Date:** 2026-12-20
- **Decider:** product owner

## Context

The rewrite is the one chance to choose the licence. Requirements: keep engine improvements open,
allow distribution through the iOS App Store, and allow closed commercial chart providers and
plugins to ship alongside the engine.

## Options

1. GPL-2.0-or-later (OpenCPN today): whole-program copyleft; conflicts with App Store terms.
2. GPL-3.0 with an App Store exception: needs every copyright holder's consent.
3. MPL-2.0: file-level copyleft, explicit patent grant, GPL-compatible, used on the App Store.
4. Apache-2.0: permissive; anyone may close their changes.

## Decision

All code in this repository is licensed MPL-2.0. The plugin SDK and WIT interface files may later
be dual-licensed Apache-2.0 by a separate record.

## Consequences

- No code may be copied from OpenCPN or other GPL sources (clean-room rule in CONTRIBUTING.md).
- Dependencies must be MPL-compatible; `deny.toml` enforces the allowlist. Copyleft dependencies
  (for example a GPLv3 UI toolkit licence) need their own record.
- Contributions use DCO sign-off.

## Revisit when

Never for existing code; a licence change would need every contributor's agreement.
