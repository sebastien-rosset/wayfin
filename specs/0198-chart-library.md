# SPEC-0198: Adding and removing charts

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0014, ADR-0032
- **Issues:** #732 (tracker #715). Builds on SPEC-0187 and SPEC-0191.

## User story

As a skipper or racer, I want to add the chart sets I download, remove charts and see which edition
of each I have, without a bad file stopping the instruments.

## What this is

A client of `engine-api` can add an exchange set, remove a chart and list the installed ones. The
engine runs `chart-compiler` as its own process, so a file that crashes or exhausts the compiler
does not stop the engine (ADR-0006). It needs no running engine, only the data directory.

## Operations

| Operation | Does |
| --- | --- |
| `installed()` (`ChartRead`) | each stored cell with what SPEC-0191 gives of it: edition, update, issue date, scale, and whether it is behind; in the order of names |
| `add_set(folder)` (`ChartChange`) | compiles the exchange set into the store (SPEC-0187) and answers for each cell |
| `remove(name)` (`ChartChange`) | removes a cell, and forgets a cancellation of it; says whether there was one |

`add_set` answers with one entry a cell: its name, what became of it (added, replaced, older,
removed, cancelled, withdrawn, refused, or only updates that brought nothing), whether the stored
cell was marked behind, why a refused one was refused, what it is behind from, and the warnings.

It fails as a whole when the compiler cannot be started, the folder is not an exchange set, the
store cannot be used, or the compiler stops before it has finished. The last carries the entries of
the cells it had finished, which stay in the store; the cell it was at is as before (SPEC-0187,
criterion 7).

The call returns when the compiler has ended. Progress and cancelling are #790.

## The compiler as a process

The engine is told where `chart-compiler` is; the default is beside the program that calls it.
`chart-compiler compile --report <folder> <data directory>` writes one line for each cell as soon
as that cell is done, then a last line that says it finished or why it did not. The lines' form is
in `chart`, which both use. A cell's name and any text from a file are escaped, so that one entry
is one line.

## Acceptance criteria

1. **Given** compiled cells, **then** `installed` gives each with its header, behind ones marked so,
   in the order of names; **given** none, **then** an empty list.
2. **Given** an exchange set, **when** added, **then** the answer has each cell's outcome, behind and
   warnings as the compiler found them, a refused cell with why.
3. **Given** a compiler that dies part way, **then** `add_set` fails as stopped, with the cells it
   had finished, and the engine's process goes on.
4. **Given** no compiler, a folder that is not an exchange set, or a store that cannot be used,
   **then** `add_set` fails and says which.
5. **Given** a stored name, **when** removed, **then** it is gone and `remove` says so; **given**
   another name, **then** `remove` says there was none.
6. **Given** any entry, **then** its line reads back as the same entry; **given** any line, **then**
   reading it does not panic.
7. **Given** the compiler itself and a set with a refused file, **then** its lines read back as the
   outcomes of the cells and it ends with the last line.

## Design

No UI. No new dependency.

## Budgets

None in `goals/budgets.toml`. Compile times are in SPEC-0187.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The call blocks until the set is compiled.** Alternative: a job with progress and cancel. A
   library client runs it on its own thread; the job can be added around the same lines (#790).
2. **No time or memory limit on the compiler.** A compiler that hangs blocks the caller, not the
   engine. A limit short enough to be useful could stop a large set on a small computer. Cost if
   wrong: a client waits until it is closed (#790 adds cancelling).
3. **The report is lines of text on the compiler's output.** Alternative: the engine compares the
   store before and after, which loses why a cell was refused and what was warned.
4. **`add_set` reads a folder, not a zip file.** The NOAA downloads are zips; unpacking needs a
   dependency and its own ADR. Cost: the client or the user unpacks first.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 5 | `crates/engine/tests/chart_library.rs` | integration |
| 2 to 4 | `crates/engine/tests/chart_library.rs`, with a stand-in compiler | integration (Unix) |
| 6 | `chart::report::tests`, fuzz target `report` | unit, property and fuzz |
| 7 | `crates/chart-compiler/tests/report.rs` | integration |

## Out of scope

- Progress and cancelling: #790.
- Commands for this in the headless program, and any screen.
- Downloading charts, and zip files.
