# SPEC-0006: The live data store

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0016, ADR-0027

## User story

As the navigation state, I want every decoded value kept with its source, time and quality, the
best source chosen for each quantity, old values reported as old, and one consistent view for every
reader, so that the renderer, the alarms, the heads and the history all see the same boat, nothing is
shown as live that is not, and a recorded session can be replayed to the same result.

## Coverage goal

This is the store of #69, the link between the decoders (SPEC-0005 to SPEC-0012, and the
transports of #71) and everything that reads boat data. It is the first stateful part of the data
path: the decoders are pure. It covers keys, values, time, staleness, several sources per quantity,
failover, publication of snapshots and their budgets. What fills it and what reads it are other
specs, listed in Out of scope.

## Scope

New module `navcore::store`; no dependency is added. Nothing in it reads the wall clock, opens a
file or a socket, or knows a sentence.

| Part | Gives |
| --- | --- |
| `Clock` | the only source of time: a monotonic `Monotonic` (nanoseconds), with `SystemClock` and `ManualClock` |
| `Key` | a vessel context (`self` or another vessel) and a Signal K path |
| `Report` | what a source tells the store: a value with its time, or "alive, no valid data" |
| `Store` | the single writer: applies reports, selects sources, publishes snapshots, hands out events |
| `Snapshot` | an immutable view of every key at one instant, with staleness worked out when it is read |
| `SnapshotCell` | the wrapper through which readers get the latest snapshot (ADR-0027) |

Values are SI (ADR-0013). Exact figures: the publish interval is 50 ms, the default staleness
timeout 5 s and the default failback time 5 s (Decisions say why).

## Acceptance criteria

Examples are hand-built. Times are `Monotonic` values from a `ManualClock`; a test never sleeps.

**Values and time**

1. **Given** a report of 12.4 m/s at `navigation.speedOverGround` from source A at time 10 s,
   **when** the store has ticked, **then** the snapshot shows that value with source A, received at
   10 s and quality `Good`, for the key (`self`, that path).
2. **Given** a snapshot, **when** the store applies more reports and publishes again, **then** the
   first snapshot is unchanged: it holds the same values, sources and times as before, however long
   a reader keeps it.
3. **Given** a value received at 10 s with a staleness timeout of 5 s, **then** a reader asking at
   14.999 s gets it `Fresh` with its age, a reader asking at 15.001 s gets it `Stale` with its age,
   and no reader gets it as live after that. The reader's time is a parameter of the read, so the
   same snapshot gives different answers at different times and the store itself reads no clock.
4. **Given** a path with its own timeout, **then** that timeout applies to it and the default to
   every other path. A timeout of zero is rejected when the configuration is built.
5. **Given** the same sequence of reports and ticks and the same `ManualClock`, **then** every
   snapshot is identical, run after run and in any order of readers (determinism, for replay).

**Sources**

6. **Given** two sources for one key, A with the higher priority, both reporting, **then** the
   snapshot's value is A's, and B's last value stays visible beside it as a source reading with its
   own time (ADR-0013: nothing is thrown away).
7. **Given** A, the selected source, sends nothing for longer than the timeout, **when** the store
   ticks, **then** the selection moves to B in that tick, one `SourceChanged` event names the key,
   A, B and the reason `Timeout`, and the value is B's.
8. **Given** A sends a report that says it is alive and has no valid data (a void sentence, SPEC-0008),
   **when** the store ticks, **then** A is treated as failed at once, without waiting for its
   timeout, with the reason `NoValidData`; A's earlier value is not shown as the key's value; it
   stays listed as A's last reading, marked `NoValidData`.
9. **Given** A has failed and B is selected, **when** A recovers, **then** A is selected again only
   after A has been usable without a break for the failback time (default 5 s); if A fails again
   before that, the time starts over and no event is raised for the aborted return. A source that
   alternates good and bad every second causes no switch at all.
10. **Given** no source of a key is usable, **then** the key has no value: a reader gets `None`, never
    the last value as live. The tick that finds this raises one `SourceChanged` event with `to: None`.
11. **Given** a key with one source, **then** there is no failover: a silent source gives a stale
    value and, once, an event with `to: None`; the value is still returned as `Stale` with its age.
12. **Given** a report from a source that is not in the key's priority list, **then** it is kept as
    a source reading and never selected; a key with no list takes sources in order of first arrival
    (Decisions).

**Publication**

13. **Given** any number of reports between two ticks closer than the publish interval, **then** at most
    one snapshot is published per interval; a tick that finds nothing changed publishes nothing and
    readers keep the same `Arc` (pointer-equal).
14. **Given** a snapshot, **then** its sequence number is larger than the previous one's and a reader
    that loads twice never sees it go down.
15. **Given** readers on other threads and one writer applying and publishing, **then** every snapshot a
    reader gets is whole: a test writes pairs of values that are always equal in one snapshot and
    readers never see them differ. A reader that holds a snapshot for the whole test never delays a
    publish (the publish count after the test equals the number of ticks).
16. **Given** the wrapper, **then** nothing outside its module can see a lock guard, and a panic in a
    thread that holds a snapshot does not stop `load` or `store`.
17. **Given** no `unsafe`, no `unwrap` and no panic in the module for any sequence of reports, ticks and
    reads, including time going backwards in a report (it is ignored for selection and counted).

**Budgets** (Decisions: the numbers, and why they are proposed)

18. **Given** the benchmark (`crates/navcore/benches/store.rs`), **then** it reports, with 1000 keys,
    16 reader threads reading at 60 Hz and a writer applying 3000 reports per second and ticking at
    20 Hz: the 99th percentile of `SnapshotCell::load`, the time of `apply` per report, and the
    time of a publish. The proposed budgets are: `load` at most 2 µs, `apply` at most 2 µs, a publish
    at most 500 µs.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them as written.

1. **Public types.** `Key { context: Context, path: Path }` with `Context::SelfVessel` or
   `Context::Other(String)`; `Path` a validated string newtype; `Value` a closed enum with `Number(f64)`
   and `Position(geodesy::Position)`; `Quality` with `Good` and `Suspect`; `Report` with a value or
   `NoValidData`; `Reading` with the value, the source, the time received, the age, `Fresh` or
   `Stale`, and the quality. Alternatives: a closed enum of all known paths; `Value` open to text and
   objects now. Trade-off: Signal K paths are open-ended (plugins, other vessels, vendor paths), so a
   closed enum would need an escape hatch anyway; text and objects have no producer yet, and a closed
   `Value` with two variants is cheap to extend and impossible to misuse. The vessel context is in
   the key now because adding it later changes every call (ADR-0013 says nothing may assume a single
   boat), at the cost of one enum nobody uses until AIS (#73). `Quality::Suspect` has no producer in
   this spec (plausibility, #120) and is tested only by being stored and returned. Recommendation: as
   written. If wrong: every consumer of the store changes; today there is none.
2. **Time is injected and staleness is worked out when read.** The store takes a `Clock`; a snapshot holds
   times received, not flags; the reader passes `now`. Alternative: the writer marks values stale at
   each tick and the snapshot says `Stale`. Trade-off: flags are cheaper to read but a snapshot can
   say `Fresh` for a value that has since aged, until the next publish, which can be a long time if
   the writer is stuck, and that is the case where the answer matters most ("no stale value shown as
   live"). Reading with `now` is always true, costs a subtraction, and makes replay exact because the
   virtual clock of a simulation is the reader's `now`. Recommendation: at read. If wrong: the
   snapshot gains a flag next to the time.
3. **One writer, private working state, publication through the cell of ADR-0027.** `apply` changes a
   private map and takes no lock; only a publish swaps the `Arc`, at most 20 times a second. So the
   lock is taken by the writer 20 times a second and by readers as often as they read; contention is
   close to nothing, which is why a std lock is enough. The working map holds `Arc<PathState>`, so a
   publish copies pointers, and an `apply` copies one `PathState` only if the last snapshot still
   shares it (`Arc::make_mut`). Alternatives: a persistent map crate (a dependency and an ADR); copy
   the whole map each time (simple; a publish of 1000 keys copies about 100 KB, 2 MB/s at 20 Hz,
   affordable but wasteful). Recommendation: `Arc<PathState>` entries. If wrong: internal to the
   module.
4. **Selection happens at the tick, not at the report.** A source that falls silent produces no report,
   so something must look at time; the tick does, for every key. A failover therefore takes effect up
   to one tick (50 ms) after the timeout. Alternative: also select on every report. Trade-off: it
   saves up to 50 ms on a failover that takes seconds to be noticed, and makes the order of reports
   inside one interval matter; selecting once per tick makes the result depend on the set of reports,
   not their order. Recommendation: tick only. If wrong: add a call in `apply`.
5. **A void report fails the source at once; a recovery needs the failback time.** Alternative: wait for
   the timeout in both directions (simplest). Trade-off: a receiver that has lost its fix keeps
   sending sentences with no data, so waiting for silence would never fail it over, which is the
   case the SPEC-0008 rule exists for; and switching back the moment a receiver sends one good
   sentence makes a marginal receiver flap between two positions. Recommendation: immediate fail,
   delayed return. If wrong: two constants and the tests that pin them.
6. **Events are drained by the owner of the store** (`drain_events()`), not sent over a channel or
   called back. Alternatives: a bounded channel; a callback. Trade-off: a callback runs inside the
   writer and can stall it, a channel needs a policy for a full queue; a drained `Vec` is bounded by
   the number of keys times the ticks between two drains and is tested without threads. The owner
   drains after each tick. If wrong: the alert manager (#127) wraps it in a channel.
7. **Numbers I chose, and why.**
   - **Publish interval 50 ms (20 Hz).** From `docs/plan.md`: a display refreshes at 60 Hz or less and
     a person reads a changing number at about 10 Hz or less (my estimate, not a source); 20 Hz is twice that. Alternative: 10 Hz (cheaper,
     perceptibly slower on a wind display) or 60 Hz (one publish per frame, three times the copying).
     Consumers that need more subscribe to the stream (#126).
   - **Default timeout 5 s.** A GNSS receiver at 1 Hz sends five sentences in that time, so five
     misses in a row is a failure and one or two are not; wind at 10 Hz is stale long before, which
     is why the mapping spec (#121) sets per-path timeouts. 5 s is a default, not a rule.
   - **Failback 5 s.** Long enough for several good reports at 1 Hz, short enough that a worse source
     is not kept for minutes after the better one is back. Alternative: 10 s or 30 s (calmer, a worse
     source for longer). Per-path configurable.
   - **A key with no priority list takes sources in order of first arrival.** Alternative: reject
     reports from unlisted sources (strict). Trade-off: strict loses data when a user plugs in a
     sensor nobody configured; first-arrival means the first source to speak wins, which is the
     behaviour of every chartplotter and is replaced by an explicit list as soon as there is one.
   - **Budgets: `load` 2 µs, `apply` 2 µs, publish 500 µs (1000 keys).** One frame at 60 Hz is 16.7 ms,
     so a `load` of 2 µs is 0.01 percent of it; `apply` at 3000 reports per second and 2 µs is 0.6
     percent of one core; a publish of 500 µs at 20 Hz is 1 percent. They are round numbers above
     what I expect (tens of nanoseconds, hundreds of nanoseconds, tens of microseconds), picked so a
     real regression, not noise, fails them. **`goals/budgets.toml` is a protected file: a human adds
     the numbers if they are accepted.** Until then the benchmark reports and nothing enforces.
   - Recommendation: as chosen. If wrong: each is a named constant or a configuration value.
8. **`arc-swap` is not used; the cell is the std lock in a wrapper** (ADR-0027). If the benchmark
   misses its budget the wrapper's body changes under its own ADR.

## Sources

References (ADR-0026 covers NMEA sentences and does not apply here):

- ADR-0013 (data model: paths, SI units, source priority, staleness, failover raises a caution,
  vessel contexts, raw values kept) and ADR-0027 (the cell and the load estimate).
- The Signal K specification (signalk.org) for path names, the `self` context and other vessels,
  which ADR-0013 adopts. No Signal K code was read.
- The load figures in ADR-0027 come from public posts (Panbo, forum answers) and are an estimate.
  Nothing here depends on them except the budgets, which are chosen with a large margin.

## Design

No UI. `Store` is a plain struct owned by one task; `Snapshot` is `Send + Sync` and immutable;
`SnapshotCell` is `Clone` (it shares an `Arc`). `Clock` is a trait with `SystemClock` (the only place
`Instant::now` is called, allowed by name in the `clippy` configuration) and `ManualClock`, which
tests and the replay of #123 drive. The clippy configuration for `navcore` also forbids
`RwLock::read`, `RwLock::write` and `Mutex::lock` outside the wrapper's module and `Instant::now`
and `SystemTime::now` outside `SystemClock` (ADR-0027), so the rules are checked by CI.

## Budgets

Criterion 18. `testing.mutation_score_min` for `navcore` and the line-coverage floor apply once the
protected `goals/budgets.toml` lists the crate; until then the mutation-on-diff job of ADR-0025
reports it.

## Tests

In `crates/navcore/src/store/tests.rs`, `crates/navcore/tests/` for threads, and
`crates/navcore/benches/store.rs`. The names are the plan.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `store::tests::first_report_is_visible` | unit |
| 2 | `store::tests::snapshots_are_immutable` | unit |
| 3 | `store::tests::staleness_is_worked_out_at_read` | unit |
| 4 | `store::tests::per_path_timeouts`, `store::tests::zero_timeout_is_rejected` | unit |
| 5 | `store::tests::replay_is_deterministic` | property |
| 6 | `store::tests::priority_and_visible_alternatives` | unit |
| 7 | `store::tests::failover_on_timeout` | unit |
| 8 | `store::tests::void_source_fails_at_once` | unit |
| 9 | `store::tests::failback_needs_the_hysteresis_time`, `store::tests::flapping_source_never_switches` | unit |
| 10 | `store::tests::no_usable_source_means_no_value` | unit |
| 11 | `store::tests::single_source_has_no_failover` | unit |
| 12 | `store::tests::unlisted_and_unconfigured_sources` | unit |
| 13 | `store::tests::publish_is_rate_limited_and_idle_publishes_nothing` | unit |
| 14 | `store::tests::sequence_numbers_never_go_down` | unit |
| 15 | `crates/navcore/tests/snapshot_threads.rs::readers_see_whole_snapshots`, `::a_held_snapshot_blocks_nothing` | integration |
| 16 | `store::cell::tests::poisoned_threads_do_not_stop_the_cell`; the clippy rule | unit / lint |
| 17 | `store::tests::never_panics_on_any_sequence`, the fuzz target `crates/navcore/fuzz` (ADR-0023) | property / fuzz |
| 18 | `crates/navcore/benches/store.rs` | benchmark |

## Out of scope

Each is a deferred item of #69, one spec per item; none is dropped.

- Plausibility: marking implausible values suspect: #120.
- Which sentence fills which path, and the per-path timeouts: #121.
- The recording format and recorder: #122. Replay, simulation mode and the speed ratio: #123. Fault
  injection and recorded-fault fixtures: #124. The line assembler and transports: #71.
- The update stream for full-rate consumers: #126. Cautions from store events: #127. Raw, calibrated and
  derived values and sensor geometry: #128.
- Persistence: the store is in memory; the history store is ADR-0016.
