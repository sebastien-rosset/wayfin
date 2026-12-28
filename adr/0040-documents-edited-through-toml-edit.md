# ADR-0040: The engine edits saved documents through `toml_edit`

- **Date:** 2026-12-28
- **Decider:** maintainer

## Context

`engine-api` is to switch a connection's outputs on and off (SPEC-0188), which writes the connection's
document (ADR-0029). The user writes these files by hand, with comments. The `toml` crate the project
uses reads a file into values and writes values back, so comments and the order of keys are lost.

## Options

1. **`toml_edit`** (MIT or Apache-2.0, from the same project as `toml`). Changes the keys asked for and
   leaves the rest of the text as it was. One more direct dependency.
2. **Rewrite the file from its values with `toml`.** No dependency; the user's comments are lost the first
   time a screen or a script switches an output.
3. **Edit the lines ourselves.** No dependency; TOML has multi-line strings and arrays, so this is a second
   TOML parser to get right, in the path that decides whether an autopilot is fed.

## Decision

Option 1. Only `engine` uses `toml_edit`, and only to change a file that is already there. Reading stays
with `config` and `toml`: a changed file is read back by that code before it replaces the old one.

## Consequences

- `toml_edit` is added to `tools/allowed-deps.txt` with the code that uses it.
- A document the engine changes keeps the user's comments.

## Revisit when

`toml` itself keeps the format of what it reads.
