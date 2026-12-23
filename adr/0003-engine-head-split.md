# ADR-0003: The engine is a library; screens and tools are its clients

- **Date:** 2026-12-20; rewritten 2026-12-23 for use without a screen

## Context

The engine is to be used in several ways: under a polished native screen, as a helm display and a
phone on the boat's network, as a navigation aid with no screen at all, from scripts and other
programs, and by an assistant over MCP. The first record kept navigation logic out of heads and named
`engine-api` as the only way in. It did not say that the engine must work with no head, what the API
carries, or what a client that is not a screen may do.

## Options

1. **A head's engine.** The API grows as screens need it. Least work now; tools and MCP then each
   reach into engine crates, and a headless build carries what screens needed.
2. **A library with one public API.** Every capability is an operation of `engine-api` first; screens,
   tools and servers are clients of it. More design before the first screen.
3. **A daemon only.** Every client, the native head too, talks over a socket. One code path, but the
   chart and its overlays pay for serialisation and copies on a Raspberry Pi.

## Decision

Option 2.

### Three layers

- **Core crates** hold the logic (ADR-0014).
- **`engine`** assembles them and does the I/O. It is the library that applications embed.
- **Clients** are everything else: the command-line tool, the native head, the network server, the MCP
  server, the web and helm-display heads, plugins. Each is its own crate or program and holds no
  navigation logic.

### One contract

- **A capability is an `engine-api` operation before it is anything else.** A client can do nothing
  that another kind of client could not be allowed to do.
- The operations are of four kinds: **read** the current state (immutable snapshots, ADR-0027),
  **subscribe** to changes, **change** things (settings and documents, routes, acknowledgements), and
  **run jobs** that take time (route check, routing, ADR-0018) with progress and cancel. Each kind is
  designed by the first spec that needs it.
- The same operations serve a client in process and over the network. A client in process reads
  without copying or serialising, so that a screen pays nothing for the boundary.
- The types of the contract are defined in `engine-api` and used by the engine, so that there is one
  definition of a value. `engine-api` may depend on `geodesy` and `config`, which are pure and depend
  on no other workspace crate, and on no other workspace crate.

### What is the engine's and what is a screen's

- **The engine's:** everything that decides what is true, what is safe or what the crew is told:
  values and their freshness, targets, alarms, CPA, route checks and routes, portrayal rules, the
  shapes of things on the chart, settings and their limits.
- **A client's:** what one screen or one output looks like: unit conversion, words and formatting,
  layout, the viewport, the selection, the time being looked at, and drawing. The engine keeps no
  state of one screen; a query that depends on a time or an area takes it as an argument.

### No screen needed

The engine and its headless clients build and run with no GPU, windowing or UI toolkit crate, and
nothing in the engine waits for a screen. Drawing is a client's work (ADR-0014).

### What a client may do is the user's policy

The API is the same whether an AI model, a script or a person with a screen is calling it. What a
caller may do is not built into the kind of client: it is a **policy** that the user sets.

- Operations are grouped by their effect: **read**, **propose** (a route or a draft that does nothing
  until a person accepts it), **change**, and **safety** (acknowledge or silence an alarm, change a
  safety setting, activate a route, enable an output). A spec that adds an operation says its group,
  and may make the groups finer.
- The policy says which of them each client has. It is configuration (ADR-0029), and changes to it
  are recorded (ADR-0016). A client is given only what it is granted, so that the rest cannot be called.
- Only the user changes the policy. No client can widen its own grants.
- **Defaults are cautious.** A client through which an AI model acts starts with read and propose, and
  a remote client with what was granted when it was paired. The user can grant more.
- **The policy can grant any operation to any client, a model's too**, alarms, the autopilot, safety
  settings and routing profiles included. For a model each of these is granted by name, never as part
  of a wider grant, and is off until then. An acknowledgement, a silencing, an activation and a change
  record which client made them, and the crew can see it. A model inside the app is a client of the
  policy like any other.
- The engine cannot tell whether a caller is a model. A client says so when it is added (the MCP
  server always does), and the grant is what is enforced.
- The network API is off by default, with pairing and TLS. Its protocol is a later record.

**What the policy does not change**, because it holds for every caller: safety floors (ADR-0017), the
route check, the output rules (ADR-0013), and no stale value shown as live. A **source** is not a
client: a value or a condition that AI, a plugin or a CEL rule feeds into the engine without asking
for an operation can still only tighten a limit, and is never output as a value (ADR-0013, ADR-0017,
ADR-0020).

## Consequences

`tools/check-deps.py` is to enforce these; today it checks only part of them, and #309 and #310 add
the rest:

- `engine-api` depends on no workspace crate but `geodesy` and `config`.
- A client crate in this workspace depends on no other workspace crate than `engine-api` and `engine`
  (to start an engine in process); the native head also on `chart-render` (ADR-0014); the plugin host
  only on `engine-api`.
- `engine` depends on `chart-render` only as a dev-dependency (ADR-0014).
- No crate depends on a client crate or on `chart-compiler`.
- The dependency tree of `engine`, without its dev-dependencies, has no GPU, windowing or UI crate.
- Only `chart-compiler` may depend on GDAL.

Where a record says that the engine serves something on a network (ADR-0013), a server that is a
client of the library does it.

A feature spec says which `engine-api` operations it adds, and its behaviour is tested there or below,
never through a screen. A Rust program can also use a core crate directly (geodesy, a parser); before
pre-release nothing is promised to either use (ADR-0030).

## Revisit when

A measured performance need cannot be met through the API boundary, or a language other than Rust
needs to embed the engine rather than talk to it.
