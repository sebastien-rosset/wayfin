# SPEC-NNNN: Title

- **Status:** Approved
<!-- Merging the pull request that adds this spec is the approval; keep `Approved`. Use
     `Draft (reason)` only if it is merged on purpose before it is ready, and `Implemented (date)`
     in the pull request that makes every criterion pass. -->
- **Charter job:** Plan | Navigate | Anchor | Review | Monitor
- **Owner:**
- **Decision records:** ADR-NNNN (if any)

## User story

As a _who_, I want _what_, so that _why_.

## Acceptance criteria

Each criterion becomes at least one test. Write them so a test can check them.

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
