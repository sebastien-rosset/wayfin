# ADR-0029: One configuration system: typed settings and named documents

- **Date:** 2026-12-23; AI clients under the user's policy 2026-12-23 (ADR-0003)
- **Decider:** maintainer

## Context

The engine will have hundreds, perhaps thousands, of parameters: vessel data, connections, alarms,
display, routing profiles (ADR-0021), performance models (ADR-0015), plugins. Today connections are
command-line arguments, read once (SPEC-0051), and nothing is saved. A flag or a file format per
feature would give each its own names, validation, defaults and screen. Heads talk to the engine only
through `engine-api` (ADR-0003), safety settings have safe directions and floors (ADR-0017), and
changes to settings are recorded (ADR-0016).

## Options

Where settings are defined:

1. **Each feature reads its own.** No framework to build; no single view, check or migration.
2. **A central schema file**, with code generated from it. One place to read, but a second language to
   keep in step, and every feature edits the same file.
3. **Typed definitions beside the feature, collected into one registry.** The compiler checks the
   types; the schema that heads and documents need is generated.

Where they are saved:

- **Text files**: readable, can be compared, copied to another boat or attached to a report, and
  repaired by hand. No transactions across files.
- **SQLite** (as for charts, ADR-0006): transactions and history, but opaque to the owner.

## Decision

**Definitions (option 3).** Every parameter a user can change is declared once, by the crate that uses
it, with: a stable dotted key, type, SI unit, default, limits, description, whether a change applies at
once or after a restart, and for a safety setting its safe direction and floor. A registry collects
them and generates a machine-readable schema. Where Signal K names the thing (`vessel.mmsi`,
`design.draft`), its name is used (ADR-0013). Constants that no user should change stay in code.

**Two shapes.** *Settings* exist once, grouped in sections. *Documents* are things there can be many
of (connections, routing profiles, sail configurations): each has a stable identifier, a name and
versions, and its fields are declared in the same way.

**Layers.** Shipped default, then the saved value. Nothing is configured on the command line: what an
engine does is what its data directory says. ADR-0017's condition sets still apply on top and only
toward safety.

**The engine owns the configuration.** Heads, and plugins for their own namespace, read the schema and
values and ask for changes through `engine-api`. A change set is validated as a whole and applied
entirely or not at all; readers then get a new immutable snapshot with a revision number. Plugins never
change a safety setting; an AI client does only when the user's policy grants it (ADR-0003, ADR-0017).

**Saved as TOML files** in one data directory, one per section and one per document, each with a
schema version, written so that a crash leaves the old file or the new one. From pre-release
(ADR-0030), newer versions migrate older files and keys the running version does not know are kept. A
file or value that cannot be read, or a key that is not known, is reported to the crew; the last good value is used where there is one, and a safety setting never
silently becomes a less safe one. Secrets are kept apart from files meant to be shared.

The registry, layering and validation are a core crate (ADR-0014); files are read and written by the
engine. `serde` and `toml` may be added for it.

## Consequences

- A new parameter needs a definition and nothing else to be saved, checked, documented and editable.
- Features add no command-line options. The engine's one argument is the data directory, which says
  where the files are; connections become documents (#211).
- CI checks that keys are unique and that every definition has a description and a valid default. From
  pre-release (ADR-0030), also that a removed or renamed key has a migration.
- The first work item is a spec with the registry, the files, `vessel.mmsi` and the connections, before
  more parameters exist.
- Not decided here: syncing between devices, settings screens, import from OpenCPN, access control.

## Revisit when

Changes often span several files, histories grow beyond what files handle well, or syncing between
devices needs more than a revision per document.
