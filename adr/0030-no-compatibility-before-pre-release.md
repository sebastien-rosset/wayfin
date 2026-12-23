# ADR-0030: No backward compatibility before pre-release

- **Date:** 2026-12-23
- **Decider:** maintainer

## Context

The project is in pre-alpha. Much of it will be refactored as the work teaches us. Keeping old names,
formats and interfaces working would leave layers of special cases in a code base that has no users to
protect yet.

## Options

1. **Keep compatibility from the start.** Nothing anyone saved or wrote against breaks; every refactor
   carries shims, migrations and version checks.
2. **No compatibility until the maintainer declares pre-release.** Refactors are clean; whoever uses a
   build may have to redo settings, delete data or change code after an update.

## Decision

Option 2. The project is in **pre-alpha** until the maintainer declares pre-release; only the maintainer
changes the stage, which `CLAUDE.md` states.

In pre-alpha nothing of the project's own is promised to stay: setting keys and files, stored data,
`engine-api`, plugin interfaces, command-line arguments, output and crate interfaces may change or go.

- Change the thing and everything that uses it in the same pull request. No shim, alias, deprecation,
  migration or fallback that reads an old form.
- No new version of an interface or format is needed for a change, and no record only because a change
  breaks one.

Unchanged: what comes from outside the project (NMEA, Signal K, chart products, other makers' devices,
another application's data) is read as ADRs and specs say; the safety rules hold, so a saved value that
is no longer understood is reported and never silently ignored; and tests are not weakened.

## Consequences

- Updating a build can require redoing its settings or its stored data.
- Reviews reject compatibility code.
- Declaring pre-release is a decision record that says which interfaces and formats are then kept, and
  adds their checks (setting migrations, interface diff checks, semantic versions).

## Revisit when

The maintainer declares pre-release.
