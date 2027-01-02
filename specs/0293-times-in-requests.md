# SPEC-0293: a request gives a time as now, as UTC or as local time

- **Charter job:** Plan, Navigate, Anchor, Review
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0037
- **Builds on:** SPEC-0086 (engine-api), SPEC-0153 (the engine's date), SPEC-0155 (local time)
- **Issues:** #1258

## User story

As a sailor, I want to enter a departure or look up a tide in the time I think in (local time where I
am going, UTC, or another zone), so that I do not convert it in my head and get it wrong by an hour.

## What this is

`engine-api` has one type for a time that a client gives, `When`, and every request that takes a date
and time takes it:

| Form | Says | Resolved as |
| --- | --- | --- |
| now | nothing else | the engine's date when the request is made |
| from now | a span, ahead or back | the engine's date when the request is made, and the span added |
| UTC | an instant | itself |
| local | a date and time of day, and a zone | the UTC instant at which a clock of that zone shows it |

The zone of a local time is one of:

| Zone | The clock meant |
| --- | --- |
| a name, such as `America/Los_Angeles` | that zone's, with its daylight saving |
| an offset, such as `-07:00` | a fixed one |
| a name and an offset | that zone's; the offset says which of two readings is meant |
| a position | that of the zone there, as `local_time` answers it |
| display | that of the setting `display.time_zone`, by the rules of SPEC-0155 |

A local time always has a date and a time of day. The zone rules are those of the time zone file in
use, so every platform resolves a time the same way.

**Answers** are UTC instants, as now. A client turns one into local time with `LocalTimes`, which also
answers for any zone of the table above, not only for a position. It also answers the instant of a
`When`, for a client that wants to show what will be meant before it asks.

**A request resolves its times once**, when it is made. What the engine keeps (a job's start, an alert,
a track) is the UTC instant, so a later change of the display zone or of the zone file moves nothing.

### A time that a clock change skips or repeats

When a clock goes forward, some times are never shown; when it goes back, some are shown twice. Neither
is guessed. The request is refused, and the refusal says which it was and gives the instants on both
sides with their offsets, so the client can ask the user. A repeated time is then given again with an
offset.

### The text form

Every client that takes a time as text (`cli` now; a network API or MCP later) reads the same one,
after [RFC 9557](https://www.rfc-editor.org/rfc/rfc9557.html):

| Text | Form |
| --- | --- |
| `now` | now |
| `now+2:30`, `now-0:15` | that long after or before now, hours (one to four digits) and minutes |
| `2027-06-01T21:00Z` | UTC |
| `2027-06-01T14:00-07:00` | local, an offset |
| `2027-06-01T14:00[America/Los_Angeles]` | local, a name |
| `2027-06-01T14:00-07:00[America/Los_Angeles]` | local, a name and an offset |
| `2027-06-01T14:00[@47.6,-122.3]` | local, a position |
| `2027-06-01T14:00[display]` | local, the display zone |

Seconds and milliseconds may follow the minutes. A date and time with neither `Z`, an offset nor
brackets is refused, as it names no instant. The position and `display` brackets are our own.

### Where it applies

| Request | Times |
| --- | --- |
| route check and routing | departure, or arrival |
| arrival estimates of a route | departure |
| tide prediction | each time asked |
| tide and current events (SPEC-0300) | from, to |
| forecast sampling | each time asked |
| chart picture | the time of the currents, and the time that chart dates are judged by, with the end of a range (SPEC-0297) |
| recorded values, track export, alert history | from, to |
| download jobs | not before |
| local time at a place | the instant |
| magnetic model and variation | the time, which gives the date |

## Acceptance criteria

1. **Given** a UTC instant, **then** every request of the table answers as it did before.
2. **Given** now and a known date, **then** the instant is the engine's date when the request is made;
   **given** an unknown date, **then** the request is refused and says why.
3. **Given** a local time with a named zone that has daylight saving, **then** dates each side of a
   change resolve with their own offsets.
4. **Given** a local time with an offset, **then** it resolves by that offset alone; an offset outside
   -12:00 to +14:00 is refused.
5. **Given** a local time with a position, **then** it resolves by the zone there, on land, at sea and
   on both sides of the antimeridian.
6. **Given** a local time in the display zone, **then** it resolves by what `display.time_zone` gives
   when the request is made, including its fallbacks, with the offset of the date asked.
7. **Given** a skipped local time, **then** it is refused with the instants before and after the change;
   **given** a repeated one with no offset, **then** it is refused with both instants and offsets;
   **given** a repeated one with either offset, **then** it resolves to that instant.
8. **Given** a name with an offset that the zone does not have at that time, **then** it is refused.
9. **Given** a zone name that is not in the file, a date that there is not (30 February, hour 24) or an
   instant out of range, **then** it is refused with which of these it is.
10. **Given** any of the text forms, **then** it reads as the table says; **given** a text with no zone,
    a date with no time, or a time with no date, **then** it is refused.
11. **Given** any text, **then** the reader accepts or refuses it without panicking (fuzz target).
12. **Given** a request of the table with several times (a list, or from and to), **then** each may have
    its own form, and one that cannot be resolved refuses the whole request, naming it.
13. **Given** a job added with a local start, **when** the display zone then changes, **then** the kept
    instant does not.
14. **Given** any time argument of `cli`, **then** it takes the text forms and prints answers in UTC.
15. **Given** a zone of the table and an instant, **then** `engine-api` answers the offset and local
    time there; **given** a name with an offset that the zone does not have then, it refuses.
16. **Given** a position and a time in any form, **then** the magnetic variation is that of the instant
    it means.
17. **Given** a time from now and a known date, **then** the instant is the engine's date plus the span,
    ahead or back; **given** an unknown date, **then** it is refused as now is.

## Design

No screen: a head gets its picker once it has a design.

`When` and the reading of its text are in `engine-api`, which has no zone rules. Resolving needs the
zone file, so `engine` does it, at its boundary, for each request: core crates such as `route` and
`envstore` go on taking UTC milliseconds. `database` writes the export of the library itself, so
`engine` gives it the resolver when it opens the library; `database` has no zone rules of its own. A read that works
with no running engine takes the computer's clock as now, and knows no own position, so a display zone
of `position` falls back there as SPEC-0155 says. A client with an engine running can resolve such a
time with it first. `cli` also takes a bare date for `--from`, `--to` and `variation`, meaning the start
(for `--to`, the end) of that UTC day.

## Budgets

No entry of `goals/budgets.toml` changes. A tide prediction of 100,000 local times resolves each by a
binary search of one zone's changes. The settings, the
zone file and now are read once a request. Measured on the build machine (release, not a Pi): 100,000
times in UTC 70 ms, in a named zone 167 ms, in the display zone 187 ms, the prediction's refusal of an
unknown station included.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 2, 6, 12, 13 | `crates/engine/tests` | integration |
| 3 to 5, 7 to 9, 15 | `crates/timezones/tests`, `crates/engine/tests` | table-driven, integration |
| 10, 11 | `engine_api::when::tests`, fuzz target `when_text` | unit, fuzz |
| 14 | `crates/cli` binary tests | integration |
| 16 | `crates/engine/tests` | integration |

## Out of scope

- Times that are data and not a question: the time of a waypoint or track point, and times in imported
  files. They are stored and exchanged in UTC.
- The monotonic times of the live stores (`Monotonic`): they are not dates.
- A job that repeats at the same local time of day across a clock change. Repeating stays a fixed
  duration (a daily job set for a local time keeps it: SPEC-0344).
- A time relative to now, such as "in two hours": #1261.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them as written.

1. **Requests take `When`.** Alternative: requests keep UTC and one call resolves a `When` first, which
   changes fewer types but leaves every client to make two calls and to choose a zone rule itself.
   Recommendation: `When` in the request, as #1258 asks. Cost if wrong: the fields go back to instants.
2. **A skipped or repeated time is refused.** Alternative: take the earlier of a repeated time and shift
   a skipped one forward, as calendars do. It never fails, and can be an hour off without saying so,
   which matters for a tidal pass. Recommendation: refuse. Cost if wrong: one rule, and clients stop
   seeing the refusal.
3. **Answers stay UTC instants.** Alternative: a request also names a zone for its answers, which saves
   a call for each time shown but adds local fields to every answer. Recommendation: UTC, converted by
   `LocalTimes`. Cost if wrong: fields added later; nothing breaks.
4. **Chart dates keep their own rule.** `When` only says which instant is asked; which day a chart
   feature is in is still the local day at the chart. Alternative: judge by the day of the zone given,
   which shows a different chart for the same instant on two screens. Recommendation: keep the chart's
   own day. Cost if wrong: one rule.
5. **`display` is a zone a request may name.** Alternative: a client reads the setting and sends a name
   or offset, which cannot express its fallbacks. Recommendation: keep it. Cost if wrong: one variant.
6. **Where `database` meets a time.** The track export is a method of the library, which `database`
   implements, so `engine` hands it a function that resolves a `When`; opened without one, it takes UTC
   alone. Alternative: `engine` wraps the whole library interface to resolve one method, some thirty
   methods passed through. Recommendation: the function. Cost if wrong: a wrapper, with no change for a
   client.
