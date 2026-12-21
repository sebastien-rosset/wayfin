# ADR-0024: mise for tool versions and tasks

- **Status:** Proposed
- **Date:** 2026-12-20
- **Decider:** product owner / maintainer

## Context

The build is plain `cargo` plus scripts in `tools/`. The list of checks lives twice, in
`CLAUDE.md` and `.github/workflows/ci.yml`, and the two can drift. Only Rust is pinned
(`rust-toolchain.toml`); Python, `cargo-deny` and `cargo-fuzz` are whatever each machine has. A new
contributor has to read two files to learn how to check a change, and the project targets Linux,
macOS, Windows and Raspberry Pi, so the tooling has to work on all of them.

## Options

1. **Keep plain cargo and scripts.** No new tool. The drift and the unpinned tools stay.
2. **Make.** Familiar, but pins nothing, and it is awkward on Windows.
3. **just.** A clean task runner, but it pins no tool versions, so a second tool would be needed.
4. **cargo xtask.** Tasks written in Rust. It adds a workspace crate and likely dependencies, and
   most of our steps are shell and Python commands that gain nothing from it.
5. **mise.** One `mise.toml` pins tool versions and defines tasks. One binary, runs on all target
   platforms, and CI can call the same tasks.

## Decision

Use mise (option 5).

- `mise.toml` at the repository root pins Python and `cargo-deny` and defines the tasks.
  `mise run check` runs every check that CI's main job runs, in the same order.
- Rust is not pinned in mise. `rust-toolchain.toml` stays the only place the Rust version is set,
  and rustup reads it. mise is a layer over cargo, not a replacement (cargo still builds the code).
- Optional heavy tools go in an environment file, so a plain `mise install` stays fast:
  `mise.fuzz.toml` adds `cargo-fuzz` (`MISE_ENV=fuzz mise install`).
- `CLAUDE.md`, `CONTRIBUTING.md` and the README point to `mise run check` as the one command to run
  before pushing. The individual commands remain valid.
- No Rust dependency is added, so `tools/allowed-deps.txt` does not change.

## Consequences

- **Easier:** one command for contributors and for Claude Code; tool versions pinned in one reviewed
  file; CI and local runs agree once CI calls the tasks.
- **Harder:** contributors need mise and rustup installed. The task list in `mise.toml` is now the
  source of truth, and `CLAUDE.md` mirrors only its headline commands.
- **Not enforced yet:** `.github/` is protected, so a maintainer switches CI jobs to
  `mise run <task>` (using `jdx/mise-action`) in a separate change. Until then the workflow file
  and `mise.toml` must be kept in step by hand, and the drift risk above remains.
- Scripts and the commands they wrap stay runnable without mise.

## Revisit when

mise stops supporting a target platform or a pinned tool, or the task list outgrows a TOML file and
needs real logic (then consider `cargo xtask` for that part).
