# Wayfin

[![CI](../../actions/workflows/ci.yml/badge.svg?branch=main)](../../actions/workflows/ci.yml)
[![CodeQL](../../actions/workflows/codeql.yml/badge.svg?branch=main)](../../actions/workflows/codeql.yml)
[![Platforms](../../actions/workflows/platforms.yml/badge.svg?branch=main)](../../actions/workflows/platforms.yml)
[![Fuzz](../../actions/workflows/fuzz.yml/badge.svg?branch=main)](../../actions/workflows/fuzz.yml)
[![Licence: MPL-2.0](https://img.shields.io/badge/licence-MPL--2.0-blue)](LICENSE)

> **Working name.** The project name appears only in this title, the GitHub repository name and
> the `repository` URL in `Cargo.toml`. Code, crates, binaries and docs use neutral names, so a
> rename touches those three places. Please keep it that way (see `CLAUDE.md`).

An intuitive, offline-first sailing tool for cruisers and racers: high performance and good defaults,
on a Rust navigation engine with a GPU chart renderer, built-in weather and coastal routing,
customisable dashboards and a touch-first UI.

**Status:** pre-alpha. The repository currently holds the guardrails (charter, decision records,
specs, CI and Claude Code configuration) and one worked example of the test-first workflow
(`crates/ingest/src/nmea0183.rs`).

## Start here

| File | What it is |
| --- | --- |
| [`CHARTER.md`](CHARTER.md) | What the product is, for whom, the quality bar and the non-goals. The fixed goal. |
| [`docs/plan.md`](docs/plan.md) | The 12-month technical plan (architecture, choices, roadmap). |
| [`adr/`](adr/README.md) | Architecture decision records: the current design direction. |
| [`specs/`](specs/) | One spec per feature, with acceptance criteria and its tests. |
| [`goals/budgets.toml`](goals/budgets.toml) | Machine-readable performance and quality budgets enforced by CI. |
| [`CLAUDE.md`](CLAUDE.md) | How Claude Code (and humans) work in this repository. |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Workflow, definition of done, sign-off. |

## Workspace

| Crate | Role |
| --- | --- |
| `engine-api` | Public engine API used by heads, plugins and remote clients. Depends only on `geodesy` and `config`. |
| `geodesy` | WGS84 positions, legs, cross-track error, projections. |
| `navcore` | Live data store, navigation state, alert manager. |
| `ingest` | NMEA 0183, NMEA 2000 and Signal K input and output. |
| `chart` | Compiled chart store and S-52 / S-101 portrayal, output as drawing instructions. |
| `chart-render` | wgpu renderer for those drawing instructions (used by `head`, and by the tests of `engine`). |
| `envstore` | Environment store and timeline engine. |
| `s100-grid` | Reads S-104 water level and S-111 surface current files. |
| `route` | Route check, look-ahead, coastal and weather routing; GPX. |
| `database` | The SQLite stores (waypoints and routes), used by `engine` only. |
| `engine` | Assembles the engine and runs it behind `engine-api`. |
| `cli` | The headless engine as a command-line tool, a client of `engine-api`. |
| `chart-compiler` | Chart compiler (the only crate allowed to use GDAL). |
| `plugin-host` | WebAssembly plugin host process. |
| `head` | Native UI application (toolkit pending ADR-0004). |

Dependency rules between crates are enforced by `tools/check-deps.py` in CI. The core crates
(`engine-api`, `geodesy`, `navcore`, `ingest`, `chart`, `envstore`, `route`, `s100-grid`) can never depend on
UI, windowing, GPU or browser libraries, so all of their logic is tested headless (ADR-0014).

## Build and test

Install [mise](https://mise.jdx.dev), then:

```sh
mise install        # Rust, Python and cargo-deny at the pinned versions (ADR-0024)
mise run build      # build everything (`mise run build:rust --release` for an optimised build)
mise run test       # all tests
mise run lint       # format check, Clippy and the repository's own rules (`mise run fmt` formats)
mise run check      # before pushing: lint, tests, licences and fuzz packages, as CI does
mise tasks          # all tasks: bench, fuzz, aarch64, ...
```

The plain `cargo` commands still work, where `cargo` is on your `PATH` (rustup's installer or
[mise activation](https://mise.jdx.dev/getting-started.html) puts it there). The Rust version is pinned
in `rust-toolchain.toml`; the other tools in `mise.toml`. Claude Code hooks need `jq` installed and `cargo` on `PATH`.

## Routes and waypoints from the command line

```sh
cargo run -p cli -- import plans.gpx     # keep the waypoints and routes of a GPX file
cargo run -p cli -- routes               # list them with their ids (also: waypoints)
cargo run -p cli -- export > all.gpx     # all waypoints and routes as GPX, or name the ids
cargo run -p cli -- delete ID
cargo run -p cli -- tracks               # where the boat has been; export one by its id
```

Each takes `--data-dir PATH` first; without it they use your data directory.

## What the boat measured

While the engine runs, it keeps every live value of the boat with the track, at the track interval, in
`values.db`. Its size is limited by `limit` in `values.toml`, 1 GB when absent.

```sh
cargo run -p cli -- values                        # every value (--from, --to, or name paths)
cargo run -p cli -- export --deltas > values.jsonl  # Signal K deltas, one a line
cargo run -p cli -- export --vtk ID > track.vtk     # a track for Velocitek tools
cargo run -p cli -- export --from 2026-12-24 ID > day.gpx
```

## Magnetic variation

```sh
cargo run -p cli -- variation 48.1 -4.5              # today; or add a date, 2027-06-01
```

A newer World Magnetic Model coefficient file, `WMM.COF`, or NOAA's high resolution one, `WMMHR.COF`, put in
the data directory, or fetched with `magnetic update [high]`, answers the dates from its epoch on; a running
engine takes it without a restart. Any file named `WMM*.COF` there is read, and each date is answered by the
model of its years. WMM2025 (valid to 2030), WMM2015v2 and WMM2020 are built in, so that a recording from 2015
on has the variation of its own time.

## Licence

[Mozilla Public License 2.0](LICENSE). See [ADR-0001](adr/0001-licence-mpl-2.0.md).
