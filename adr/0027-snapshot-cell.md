# ADR-0027: How readers get the store's snapshot

- **Date:** 2026-12-21
- **Decider:** product owner

## Context

The live data store (ADR-0013, #69) is written by one task and read by many: the renderer, the
alarms, the UI heads, routing, the history writer, the network outputs and the plugins. The plan
(`docs/plan.md`) and `crates/navcore/CLAUDE.md` say readers get immutable snapshots "without locks".
That wording was written as a principle before anyone had counted the load.

The load, as far as I could find (some of it from forum posts and one blog, so an estimate, to be
replaced by the numbers of the project's own logs):

- A NMEA 2000 bus runs at 250 kbit/s. With 8 data bytes and about as many header bytes per frame,
  the ceiling is roughly 1900 frames per second per bus. Measured buses are far below it: 77 to 122
  frames per second for a weather station and a simulated two-engine boat, and a momentary 228 for
  a chatty display (Panbo, 2010).
- A race boat with two or three buses, NMEA 0183 and Signal K is about 500 to 3000 updates per
  second at the extreme.
- Readers: 10 to 20, at 1 to 60 Hz.

At that rate the cost of a read lock is not the issue. An uncontended read takes tens of
nanoseconds; the writer holds the write lock for well under 1 percent of the time. What matters is
what a lock allows:

1. **A slow reader stalling ingest.** A reader that holds a lock while it formats, clones or waits
   blocks the writer, and the writer blocks every other reader and the input path.
2. **A reader seeing a half-updated state.** Position from this instant, heading from the last.
3. **Replay and tests that are not deterministic.**

Immutable snapshots deal with 2 and 3. The cell that publishes them decides 1.

## Options

1. **`arc-swap`** (MIT or Apache-2.0, to be checked against `deny.toml`): wait-free reads, no hold
   time at all. One more dependency, an ADR and an entry in `tools/allowed-deps.txt`, and a crate
   whose maintenance has to be watched. `docs/plan.md` names it.
2. **`RwLock<Arc<Snapshot>>` from the standard library, behind a wrapper that only offers
   `load() -> Arc<Snapshot>` and `store(Arc<Snapshot>)`.** A reader holds the lock for the time of
   one `Arc` clone, a writer for the time of one pointer swap. The guard never leaves the wrapper, so
   nobody can hold it across work: the hold time is bounded by construction, not by discipline. No
   dependency. Reads can wait for the nanoseconds a swap takes.
3. **A bare `RwLock<Snapshot>` or `Mutex`, readers use the guard.** Smallest code; every reader holds
   the lock while it reads, so item 1 above is possible and the rule is discipline only.
4. **Per-path atomic cells, no snapshot.** Lock-free, but readers cannot see a consistent set of
   values (item 2), and replay cannot compare states.

## Decision

Option 2. The store publishes immutable snapshots, at most once per publish interval (50 ms), through
a `SnapshotCell` in `navcore` that wraps `RwLock<Arc<Snapshot>>` and exposes only `load` and `store`.
A poisoned lock is recovered (the content is an `Arc`, always whole), never a panic.

The rule that replaces "no locks on the read path":

- **No reader can delay the writer or another reader by more than the time to copy a pointer, and no
  lock guard is ever visible outside the wrapper.**
- A reader that wants to keep a snapshot keeps its `Arc`, as long as it likes; that blocks nothing.

`crates/navcore/CLAUDE.md` and `docs/plan.md` are changed to say this, in this pull request.

The choice is reversible at the price of the wrapper's body: if the benchmark of SPEC-0006 misses its
budget under the race-boat load model, `arc-swap` replaces the inside of `SnapshotCell` under its own
ADR, and no caller changes.

## Consequences

- No new dependency now. `arc-swap` is not added to `tools/allowed-deps.txt`.
- SPEC-0006 carries the reader and writer budgets and a benchmark that checks them; a miss reopens
  this decision.
- A `clippy` configuration for `navcore` forbids `RwLock::read`, `RwLock::write` and `Mutex::lock`
  outside the module of the wrapper, so the rule is enforced by CI, not by review.
- A publish interval of 50 ms means a reader sees a value up to 50 ms after it arrived. Consumers that
  need the full rate (for example performance calculations on wind at 10 Hz or more) subscribe to the
  update stream, not to snapshots; that is a later spec.

## Revisit when

The benchmark misses its budget; a measured contention appears on the target hardware (Raspberry Pi
class, 4 cores); or the number of readers grows by an order of magnitude.
