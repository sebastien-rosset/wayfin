# SPEC-0076: Settings, and the own MMSI as the first one

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0029, ADR-0013, ADR-0014

## User story

As a skipper, I want to write my boat's MMSI down once, where all settings are kept, so that my own boat is
never shown or alarmed as another ship.

## Rules

**Definitions**

- A setting is defined once, by the crate that uses it: a key of two or more names joined by dots
  (`vessel.mmsi`, `design.draft.maximum`), as Signal K names it where it does (ADR-0029). Each name starts
  with a lower case letter and goes on with letters, digits and `_` (`design.aisShipType`). A type (yes or no, whole number with limits, number with a unit and limits, text with a pattern and a
  check), a default or none, whether a change applies at once or after a restart, and a description.
- A registry collects the definitions. It refuses a key used twice or badly formed, a key that is also the
  beginning of another (a file cannot hold both), a second name `schema` (it is the file's version), an empty
  description and a default that its own type refuses.
- The registry generates a JSON Schema, committed as `docs/settings.schema.json`; a test fails when it differs.

**Layers**

- Default, then the saved value. No argument of the engine sets a value: the one argument is the data
  directory.
- Saved values are in `<data directory>/<section>.toml`, the section being the first name of the key: one key
  for each further name, in tables where there are more (`design.draft.maximum` is `maximum` under `[draft]` in
  `design.toml`), and `schema = 1`. A missing or other version is said on the error output, and the values that
  are understood still count.
- The data directory is given with `--data-dir PATH`. A path that is not a directory stops the engine with a
  message.
- Without it, the engine uses the user's directory of the platform, makes it if it is not there, and says
  which it is on the error output. Its name is the last part of the repository URL in `Cargo.toml`, taken
  when the engine is built.

  | Platform | Directory |
  | --- | --- |
  | Linux and others | `$XDG_DATA_HOME/<name>`, else `$HOME/.local/share/<name>` |
  | macOS | `$HOME/Library/Application Support/<name>` |
  | Windows | `%APPDATA%\<name>` |

  A variable that is empty, or on Linux and macOS not an absolute path, counts as not set. With none to
  use, or a directory that cannot be made, the engine says so and stops.
- A file that cannot be read, a value that its type refuses and a key that nothing defines are said on the
  error output, and the default is used. Other values of the file still count. Nothing is written.
- Any other argument, `--set` included, stops the engine with a message that names it.

**The own MMSI** (`vessel.mmsi`, text, no default, applies at once)

- Nine digits, not all zero, and not of a distress beacon (970, 972, 974).
- With it, the target of that MMSI is marked as the own vessel, and **no other target is**: what a
  transponder says the own MMSI is (SPEC-0066, SPEC-0072) is not used.
- Without it, the own MMSI is learnt from the transponder as before.

## Acceptance criteria

1. **Given** definitions that break a rule of the registry, **then** it is refused; good ones are found by key.
2. **Given** each type, **then** values at its limits are taken and values beyond them refused.
3. **Given** default and saved values, **then** the saved one wins and each says which it is; a bad saved value or
   unknown key is a problem and is not used.
4. **Given** the registry of the app, **then** the committed schema is what it generates.
5. **Given** a data directory with a good, a broken or no file, **then** the values and problems are as said.
6. **Given** the own MMSI, **then** its target is marked whether it was heard before or after, and only it;
   **given** it is taken away, the transponder's marks again.
7. **Given** a log with the own ship's report and `vessel.mmsi` from a file, **then** the engine prints
   that target as the own vessel.
8. **Given** `--set` or any other argument but the data directory, **then** the engine names it and stops.
9. **Given** the variables of each platform, **then** the default directory is the one of the table; with none
   to use there is none.
10. **Given** the binary without `--data-dir`, **then** it reads the default directory, making it if needed, and
    says which; with none it says to give `--data-dir` and stops.

## Design

No UI. A core crate `config` (definitions, registry, schema, layers); `navcore::settings` defines
`vessel.mmsi` and `Store::set_own_mmsi` takes it; `engine::config` collects the definitions and reads the
files. `toml` is added for reading them (ADR-0029).

## Budgets

None of `goals/budgets.toml` changes.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 3 | `config::tests` | unit, property |
| 4, 5 | `engine::config::tests` | unit |
| 6 | `navcore::targets::tests` | unit |
| 7, 8, 10 | `crates/engine/tests/binary.rs` | integration |
| 9 | `engine::data_directory::tests` | unit |

## Out of scope

- Changing and saving settings, and `engine-api`: #275.
- Connections as documents: #211.
- Safe direction and floor of safety settings: #276.
- A warning when the transponder says another MMSI: #272.
- Migrations of renamed or removed keys: none before pre-release.

## Sources

ITU-R M.1371 as recorded in SPEC-0066 (the ranges of the distress beacons). JSON Schema draft 2020-12.
