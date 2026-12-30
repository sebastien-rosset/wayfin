# SPEC-0110: Alerts for limits the crew sets on live values

- **Charter job:** Navigate, Anchor, Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0017 (alarm settings), ADR-0029 (documents)
- **Issue:** #370
- **Builds on:** SPEC-0006 (the store), SPEC-0099 to 0101

## User story

As a skipper, I want to say "tell me when the water is under 3 m" or "when the battery is under 12.2 V", and
to be told when that cannot be watched, so that I do not rely on a watch that is not there.

## Behaviour

A **limit** is a document `limits/<name>.toml` in the data directory, followed as the other documents:

| Field | Meaning |
| --- | --- |
| `path` | a number of the own vessel in the store, e.g. `environment.depth.belowKeel` |
| `below` or `above` | the limit, in SI units; exactly one |
| `priority` | `alarm` (default), `warning` or `caution` |
| `delay` | seconds past the limit before the alert, default 5, 0 to 600 |
| `margin` | how far back over the limit ends it, in the value's unit, default 0 |
| `magnitude` | compare the absolute value (cross-track error), default false |

There are no built-in limits: a depth that suits one boat is wrong for another.

| Kind | Priority | Raised when | Ends when |
| --- | --- | --- | --- |
| `limit` | the limit's | every fresh value for `delay` is past the limit | every fresh value for `delay` is back by `margin`, or the limit is removed |
| `limit.blind` | warning, or caution for a caution limit | no fresh value for 30 s, also from the start | a fresh value is back, or the limit is removed |

Subject the limit's name, origin `limits`; values: the value and the limit. **A stale or missing value never
ends `limit`:** it becomes *unknown*. A gap shorter than 30 s does not restart the delay. A document that
cannot be read is a notice, and the limit that was running stays.

A path that turns out to hold no number (a position, a time, a word) is named in a notice and is as one
with no value. A changed limit is assessed against the new numbers with no delay.

**Through `engine-api`** (#425). `Engine::limits` lists the limits in force. `LimitControl`, of the
*safety* group (ADR-0003) and so named for one client, sets a limit, which writes its document whole
and applies it at once, and removes one, which deletes its document. A limit that is set is refused,
with every field that is wrong, when its document would be; a new one also when there are 64 documents,
or when its name is not 1 to 64 ASCII letters, digits, `-` or `_`. Each change is a notice that names
the client.

**What cannot be read.** A document that no limit runs from because it has never been read well, and a
`limits/` folder that cannot be read, each raise a `limit.blind` warning at once, ended when it can be
read. The values of a live `limit` are told anew at most once a second.

## Acceptance criteria

1. **Given** a depth limit and a depth under it for the delay, **then** one alert with both values.
2. **Given** a value flapping across the limit faster than the delay, **then** nothing; with an alert live and
   a margin, flapping within the margin keeps it.
3. **Given** a live alert and the value goes stale, **then** it is unknown and `limit.blind` is raised.
4. **Given** a limit on a path that never gets a value, **then** `limit.blind` after 30 s.
5. **Given** values that come and go, all past the limit, **then** the alert is raised all the same.
6. **Given** a limit removed or changed, **then** it is ended, or assessed against the new numbers at once.
7. **Given** a document with no limit or both, a path that is no number or a number that is not finite,
   **then** a notice names it.
8. **Given** `magnitude`, **then** a cross-track error to either side raises.
9. **Given** any bytes as a limit document, **then** reading does not panic (fuzz target).
10. **Given** more than 64 limit documents, **then** the first 64 by name run and a notice says so.

11. **Given** a limit document that has never been good, or a folder that cannot be read, **then**
    `limit.blind` until it can.
12. **Given** a live alert, **then** a change that leaves the numbers alone ends nothing, and time with no
    value does not count towards its end.

13. **Given** a running engine, **when** a client sets a limit, **then** its document holds it, it is
    listed, and it is watched at once; setting it again replaces it.
14. **Given** a limit, **when** a client removes it, **then** its document is gone, it is not listed and a
    live alert of it ends. Removing one there is no document of is refused.
15. **Given** a limit that is not valid, a new name outside the rule, or a 65th document, **then** it is
    refused and nothing is written.
16. **Given** a limit set or removed, **then** a notice names it and the client.

## Budgets

No new entry. A tick reads one value for each limit, at most 64.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 6, 8 | `navcore::limits::tests` | unit, manual clock |
| 7, 10 | `engine::limits::tests` | unit |
| 9 | `crates/engine/fuzz` (`limit_file`) | fuzz |
| 13 to 16 | `crates/engine/tests/limits.rs` | integration |
| 1, 3 | `engine::inputs::tests` | from sentences |

## Out of scope

- The crew's own rules in CEL (ADR-0008), which need a new dependency: #422.
- Rates of change (falling pressure) and angles (wind direction): #424.
- Screens for limits: see #20 and the `ui` issues.
- Condition sets that tighten limits: #20. Look-ahead on the chart: #372.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **One general limit on any number, not one feature for each of depth, wind and battery.** Alternative: named
   settings `alarm.depth` and so on; easier to find, and each new value is code. Cost if wrong: the
   document format changes.
2. **This spec leaves CEL rules out**, although the issue's "Done when" names one, so that limits do not wait
   for a dependency decision. The issue is narrowed and the rest filed.
3. **Alarm by default.** Alternative: warning. A limit someone wrote down is meant to be heard. Cost if wrong:
   one default.
4. **`limit.blind` is a warning**, which becomes an alarm after 5 minutes unacknowledged. Alternative: a
   caution, which lets a dead sounder go unnoticed. Cost if wrong: noise when instruments are switched off;
   removing or acknowledging it stops that.
5. **Setting a limit writes the whole document**, so comments and layout a person wrote in it are lost.
   Alternative: change only the fields, which keeps them and is more code. Cost if wrong: lost comments.
6. **Limits are of the *safety* group**, since changing one changes what alarms. Alternative: *change*, with
   routes; a client allowed to edit routes could then silence a depth alarm by removing it.
