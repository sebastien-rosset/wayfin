# SPEC-NNNN: Title

- **Charter job:** Plan | Navigate | Anchor | Review | Monitor
- **Owner:**
- **Decision records:** ADR-NNNN (if any)

## User story

As a _who_, I want _what_, so that _why_.

## Acceptance criteria

Each criterion becomes at least one test. Write them so a test can check them.

A test says which criteria it covers in its comment (`SPEC-NNNN, criteria 1 and 2`, or `Criterion 2`
in a file whose `//!` header names the spec). Until there is a test, a line here says which issue
will bring it, or CI fails: `Not implemented: #N`, or `Not implemented: #N, criteria 3 to 5`. The pull
request that implements them takes the line out.

1. **Given** _context_, **when** _action_, **then** _observable result_.
2. ...

## Design

Links to design frames for every state (empty, loading, error, offline, day, dusk, night, rough
weather; phone, 7" helm, desktop). Required for any UI change.

## Budgets

Which entries in `goals/budgets.toml` apply, and any extra limits for this feature.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `crate::module::tests::name` | unit / property / golden image / replay / visual |

## Out of scope

What this spec deliberately does not cover. Each item links to a GitHub issue (label `deferred`);
nothing is dropped silently. If the goal is broad coverage, say so and link the tracking issue.
