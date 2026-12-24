# SPEC-0086: engine-api, the first slice: live state for any client

- **Charter job:** Navigate, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0003, ADR-0013, ADR-0014, ADR-0027, ADR-0029

## User story

As someone who builds on the engine (a screen, a script, a server), I want to start it and read the
boat's live state through one documented API, so that I can use it as a navigation aid with no screen
and without knowing how it works inside.

## Scope

What the headless engine does today (SPEC-0051, SPEC-0077), behind `engine-api`, with no change of
behaviour except what criterion 11 adds. It is the **read** kind of ADR-0003 only.

- `engine-api` defines the types a client reads: keys and paths, values, readings with source, age,
  freshness and quality, the readings of each source of a key, AIS targets, safety messages, the
  received course, the state of each connection with its counters (dropped lines, lines over the
  standard's length), each field documented. It also defines the trait that gives them, which lists the
  keys that have a value, and says when every input has ended. These types have no logic of the store:
  `transport`'s states and reasons get equivalents that `engine` maps, a code is a string that a
  remote client can also build (not `&'static str`), and what reads a target at a time
  (`motion`, `extents`) moves with its data.
- **The handle supplies the time.** A reading's age and freshness are computed on the engine's clock
  when it is read, so that no client passes a `now` of its own.
- `engine` gives one way to start an engine on a data directory, which returns the handle that
  implements the trait and stops the engine when it is dropped. It runs the engine on its own threads,
  so that the client has no loop to drive. It also says where the user's data directory is on each platform
  (SPEC-0076), for a client that was given none. Its other modules are no longer part of the contract: the
  tests in `crates/engine/tests` that use them move into the crate with every assertion kept, and the
  connection-file fuzz target keeps an entry point.
- `engine` uses `chart-render` only as a dev-dependency.
- A new client crate, `cli`, holds what `engine/src/main.rs` and `engine/src/report.rs` hold: the
  arguments, the printing and the words. The binary keeps its name and output.
- The statements this makes stale change with it: the crate map in `CLAUDE.md`, `README.md`, the
  `CLAUDE.md` of `engine` and `chart-render`, the crate docs of `engine-api` and `docs/plan.md`.

## Acceptance criteria

1. **Given** a data directory with a connection to a recorded log, **when** a test starts the engine
   using only `engine` and `engine-api`, **then** it reads the log's values with source, age,
   freshness and quality, and the AIS targets.
2. **Given** a running engine, **when** a value is not renewed within its timeout, **then** a read
   says it is stale, and a key with no value has no reading.
3. **Given** a client that keeps a snapshot, **when** new input arrives, **then** a newer snapshot is
   published while the old one is held, and the old one does not change (ADR-0027).
4. **Given** a client in process, **when** it takes a snapshot twice with no publish between, **then**
   both are the same allocation: nothing is copied.
5. **Given** a connection that goes down, **when** its state is read, **then** it says down and why.
6. **Given** a data directory with a saved setting or connection that cannot be read, **when** the
   engine starts, **then** the problem is readable through the API, as it is printed today.
7. **Given** a running engine, **when** a connection document is added, changed or removed, **then**
   reads follow it, as in SPEC-0077.
8. **Given** a handle, **when** it is dropped, **then** every connection stops within 2 s, as in
   SPEC-0051: the peer of a TCP connection sees it close.
9. **Given** the `cli` binary, with the arguments and data directories of the existing binary tests,
   **then** it prints what the engine binary printed, and without `--data-dir` it uses the same
   default directory.
10. **Given** the workspace, **then** `check-deps.py` fails if `engine-api` depends on a workspace
    crate other than `geodesy` and `config`, if `cli` depends on one other than `engine-api` and
    `engine`, if any crate depends on `cli`, if `engine` has `chart-render` as a normal dependency, or
    if the normal dependency tree of `engine` has a GPU, windowing or UI crate. The tests of `cli` may
    also use `geodesy`, `ingest` and `navcore`, to make the data that they print.
11. **Given** an NMEA 2000 value that no NMEA 0183 sentence gives (a trim tab, say), **then** the
    tool prints it too, with its SI unit.
12. **Given** an engine that stopped by itself, **then** the handle says it failed and not that it
    finished, shows no connection, and the tool exits with a failure.

## Design

No screen. Every line the binary printed before is the same. It now also prints the values of paths
that only NMEA 2000 fills (attitude yaw, trim tabs, engines, tanks, batteries), which it left out.

## Budgets

The `[store]` entries of `goals/budgets.toml` apply (snapshot load, apply, publish). The store
benchmark of SPEC-0006 is run before and after, with reads through the trait, and the pull request
reports both.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 6, 7 | `crates/engine/tests/api.rs` | integration (replay) |
| 2 to 5, 8 | `crates/engine/tests/api.rs` | integration (criterion 2 sets a short timeout or uses a test clock) |
| 12 | `engine::handle::tests` | unit |
| 9 | `crates/cli/tests/binary.rs`, `crates/cli/tests/recording.rs`, `crates/cli/src/report/tests.rs` | integration, unit |
| 11 | `crates/cli/src/report/tests.rs::a_path_that_only_nmea2000_fills_is_printed` | unit |
| 10 | `tools/tests/` | unit |

## Out of scope

- Subscribing to every change: #126.
- Changing settings and documents: #275.
- The network API: #311. Signal K output: #312. The MCP server: #313.
- What a client may do: this slice only reads, so there is nothing to refuse; the permissions arrive
  with the first operation that changes something (#317, #275).
- Alarms without a screen: #314.
- Jobs (route check, routing): the route specs.

## Decisions

1. **The snapshot is a trait, and its records are types of `engine-api`.** The store keeps its own
   layout and implements the trait; a client over the network will implement it on what it received.
   Alternative: move the whole snapshot type into `engine-api`. Trade-off: no dynamic call, but the
   store's layout becomes public and every change of it changes the contract. Recommendation: the
   trait. Cost if wrong: a refactor of the two crates, free before pre-release.
2. **A new crate `cli` for the tool.** Alternative: keep the binary in `engine`. Trade-off: one crate
   fewer, but nothing then stops the tool from using engine internals, and the API is not proved.
   Recommendation: the crate.
3. **The engine runs its own threads.** Alternative: the client calls `run_once`, as the binary does
   now. Trade-off: a caller decides the scheduling, but every client has a loop to get right, and a
   slow one delays ingest. Recommendation: its own threads.
