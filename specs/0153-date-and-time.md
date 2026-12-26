# SPEC-0153: The date and time when the computer's clock is wrong

- **Charter job:** Navigate, Review
- **Owner:** product owner
- **Decision records:** ADR-0016 (clock anchors), ADR-0035 (the monotonic clock decides freshness), ADR-0003, ADR-0014
- **Builds on:** SPEC-0068 (`navigation.datetime`), SPEC-0095 (recordings), SPEC-0148 (magnetic variation)

## User story

As a skipper whose computer has no clock battery, I want the app to take the date and time from the
boat's satellite receiver, so that tracks, recordings and variation are right without my setting a clock.

## The case

A computer with no battery-backed clock starts in one of two ways: at 1970, or, where the system saves the
time to disk ([systemd-timesyncd](https://man.archlinux.org/man/systemd-timesyncd.8.en) does), at about the
time it was last running. The second looks plausible and may be weeks behind. Testing for 1970 is
therefore not enough.

## The engine's date

The engine keeps its own date: a time in UTC tied to its monotonic clock. Whatever in the engine needs a
date reads this one, never the computer's clock directly. It is chosen in this order:

| Source | When |
| --- | --- |
| **Satellites** | a satellite time was accepted since the engine started; it then runs on the monotonic clock |
| **Computer** | none was, and the computer's clock is not earlier than the date the app was built |
| **Unknown** | neither |

The engine does **not** change the computer's clock.

**Accuracy** is about a second, enough for tracks, logs, tides, the sun and variation, and not for timing a
start line to a tenth or for serving time to other computers. A report arrives after the instant it names,
and nothing corrects for that delay: without a pulse-per-second signal, "you can't expect accuracy to UTC
much better than 1 second" ([gpsd's time service guide](https://gpsd-jamesb-fe80-2b10348f1f5b16e55704b20891dfdba40d8ac9d07387ec.gitlab.io/gpsd-time-service-howto.html)).

**A satellite time** is the date and time of:

- a valid NMEA 0183 RMC, or a ZDA;
- an NMEA 2000 129029 with a live fix, 126992 whose source is GPS or GLONASS, or 129033.

It is **accepted** when all of these hold:

- it comes from a live connection, never from a log that is being played;
- it is not earlier than the date the app was built (a receiver whose week number has wrapped is 19.6
  years behind);
- a second report from the same connection agrees with it: the two times differ by what the monotonic
  clock measured between them, within 2 s.

While a ZDA is the only kind heard it is used; once another kind was accepted, a ZDA (which cannot say that
the receiver has no fix) changes nothing. Each later accepted time replaces the tie, so a receiver that is
corrected corrects the engine.

Bringing the NMEA 2000 times into `navigation.datetime` is #561, which this builds on for NMEA 2000.

## Acceptance criteria

1. **Given** a computer clock at 1970 and no satellite time, **then** the date is unknown.
2. **Given** a computer clock at 1970 and two agreeing satellite times, **then** the date is theirs, the
   source is satellites, and it advances with the monotonic clock after the reports stop.
3. **Given** a computer clock after the build date and three weeks behind two agreeing satellite times,
   **then** the date is the satellites'.
4. **Given** one satellite time alone, or two that do not agree, **then** the date does not change.
5. **Given** times earlier than the build date, a void RMC, a 129029 without a live fix, or a 126992 from a
   local crystal clock, **then** the date does not change.
6. **Given** a log connection with valid times, **then** the date does not change.
7. **Given** an accepted RMC and then a ZDA pair that says otherwise, **then** the date is the RMC's.
8. **Given** an accepted satellite time, **then** what is recorded afterwards (line times, row times, names
   of new files, and the times of `candump` lines read from SocketCAN) uses it, and so does the computed
   variation.
9. **Given** an unknown date, **then** there is no computed variation, and recording goes on with the
    computer's clock.
10. **Given** `engine-api`, **then** a client can read the date, its source, and by how much the computer's
    clock differs from it. `cli` prints the three.
11. **Given** any of the above, **then** the computer's clock is not set, and freshness, order and failover
    are unchanged.

## Design

The choice is a small type in `navcore` that takes `(satellite time, connection, kind, monotonic time)` and
the computer's time, with no clock of its own. `engine` owns it and passes the date to the recorder and the
magnetic model. There is no global function: code that needs a date is given it, and code that measures how
long something took keeps using the monotonic clock. `transport`, which stamps SocketCAN frames and may not
depend on `engine`, is given a function by it. A clippy `disallowed-methods` rule, as `navcore` has, forbids
`SystemTime::now` in `engine`, `transport`, `ingest` and `route`, with one allowed place in `engine`. The
build date is set when the engine is compiled, from `SOURCE_DATE_EPOCH` where that is
set, so that builds stay reproducible. Tests give it as a value. No dependency is added. No screen: a head
shows the date and its source once it has a design.

## Budgets

`[store]` in `goals/budgets.toml`, unchanged.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **The engine keeps its own date and leaves the computer's clock alone.** Alternative: set the computer's
   clock from satellite time, as the Signal K plugin
   [set-system-time](https://www.npmjs.com/package/@signalk/set-system-time) does (opt-in there, through
   `sudo date`). That also fixes other programs on the computer. But it needs administrator rights, differs
   on each system, is impossible on phones and tablets, can disturb a network time service, and a bad
   receiver would then move the time of the whole machine. Recommendation: keep our own, which fixes what
   the app shows and records with no setup; offer setting the clock later, off by default (#564). Cost if
   wrong: one opt-in feature is added; nothing here changes.
2. **Satellites win over a computer clock that looks right.** Alternative: use them only when the computer
   says an impossible date. That misses the clock restored from disk, which is the common case. Trade-off: a
   computer kept right by the internet is overridden by a receiver that is wrong but later than the build
   date. Recommendation: satellites. Cost if wrong: one condition.
3. **Earlier than the build date is rejected.** Alternative: no lower bound, which accepts 1970 and wrapped
   week numbers. Trade-off: a copy of the app that is over 19.6 years old would accept a wrapped date.
4. **Two agreeing reports, within 2 s.** Alternative: take the first. One damaged but well-formed sentence
   would then date a recording wrongly. 2 s allows for a sentence that is late on a serial line or through a
   gateway; the cost is a delay of about a second at start. A receiver slower than that would never be
   accepted, and the number would need to grow.
5. **A time from satellites is kept after they are lost.** Alternative: fall back to the computer's clock,
   which is known to be worse. A computer's monotonic clock drifts by
   seconds a day at most. It may not count the time the computer sleeps, so after a sleep the date is behind
   until the next satellite time.
6. **What was recorded before the first satellite time keeps its wrong time** (#565). Alternative: hold
   recording until the date is known, which records nothing on a boat with no receiver.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 7 | `navcore::date::tests` | unit, table-driven |
| 8, 9, 11 | `engine` tests | replay and live input, injected clocks |
| 10 | `engine-api` and `cli` tests | unit |

## Out of scope

- Mapping the NMEA 2000 time messages into `navigation.datetime`: #561.
- Setting the computer's clock: #564.
- Correcting what was recorded before the date was known: #565.
- Deliberately false satellite signals (spoofing). Nothing checks a time against another receiver.
- The local time zone. Dates here are UTC.
