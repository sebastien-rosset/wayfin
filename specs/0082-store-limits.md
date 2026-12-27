# SPEC-0082: Limits of the live data store

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0027
- **Builds on:** SPEC-0006 (which left growth unbounded, Decision 14)

## User story

As a skipper who leaves the app running for weeks next to a faulty or chatty device, I want it to keep a bounded
amount of data, so that it does not slow down or run out of memory.

## Rules

- The store holds at most **1024 keys** (`MAX_KEYS`). A report for a further key is refused.
- A key holds at most **32 sources** (`MAX_SOURCES_PER_KEY`). When it is full, a report from a new source takes
  the place of one that is not selected, in this order: the one silent the longest for more than the key's
  timeout, measured at the store's latest tick; else one that says it has no valid data; else one placed after
  the new source, by the key's priority list or, without one, by its connection (SPEC-0171), the worst first.
  Otherwise the report is refused.
- At most **1024 source-change events** (`MAX_EVENTS`) wait for `drain_events`. Older ones are dropped.
- Each of the three is counted: `refused()`, `evicted()` and `dropped_events()`.
- AIS targets, safety messages and received courses have their own limits (SPEC-0066, 0069, 0079).

## Acceptance criteria

1. **Given** a store with 1024 keys, **then** a report for another is refused and counted, and reports for the
   keys held are still taken.
2. **Given** a key with 32 sources that all spoke within its timeout, **then** another source is refused and
   counted.
3. **Given** a full key with a source silent for longer than the timeout, **then** a new source takes its place,
   counted as evicted; the one silent the longest goes first; the selected source and the order of the others are
   unchanged.
4. A report stamped ahead of the latest tick does not make a live source silent.
5. **Given** more events than 1024 without a drain, **then** the newest 1024 are kept and the others counted.
6. No sequence of reports and ticks exceeds a limit or panics (property test and fuzz target).
7. **Given** a full key, **then** a source with no valid data makes room for a new one.
8. **Given** a full key, **then** a new source takes the place of one placed after it, by the priority list or
   the connection (SPEC-0171), and never of one placed before.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A full key never gives up the selected source, nor a live one for one that is no better.** Alternative:
   evict the oldest even when all are live; 33 live sources of one value would then push each other out and the
   selection would jump. Cost if wrong: on a key without a priority list, a 33rd sender is refused while 32
   others of connections no less preferred keep sending values, even if theirs are wrong.
2. **Keys are never evicted.** The paths the engine fills are a fixed table of about a hundred, plus those the
   user assigns and those of engines, tanks and batteries, at most 544 (SPEC-0092). Alternative: drop keys silent for a day. Cost if wrong: after 1024 different paths, a new one is
   refused until restart.
3. **The numbers.** 1024 keys is about ten times the paths filled today. 32 sources is far more than the devices
   that measure one thing on one boat, and keeps the scan of a key's sources, done on every report, short. 1024
   events is one for every key at once. They are constants; a boat that reaches one raises it.
4. **Nothing shows the counters yet.** The alert manager (#127) is the reader that would raise a caution.

## Design

No UI. `navcore::store`.

## Budgets

`[store]` in `goals/budgets.toml`: the check on a report is a length comparison while a limit is not reached.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5, 7, 8 | `navcore::store::tests` | unit |
| 6 | `navcore::store::tests::no_sequence_exceeds_the_limits`, the `store_apply` fuzz target | property, fuzz |

## Out of scope

- Cautions from the counters: #127.
