# SPEC-0022: NMEA 0183 outputs: encoders and the output guard

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (outputs to the boat's networks), ADR-0014, ADR-0023, ADR-0025, ADR-0026

## User story

As a sailor, I want the plotter to be able to steer my autopilot along the active leg (APB, RMB, XTE, BWC,
BOD, WPL), but only when I have switched that output on, only from values the engine computed from live
data, never from stale data, and with a warning when it stops, so that a fault in the plotter can never turn
into a boat that keeps following an old course.

## Coverage goal

Part of #74 and #130 (outputs of NMEA 0183), the part that decides what is allowed to be said and how it is
said. The wire is not touched: no connection is written to (tracked in #150).

1. **Encoders** for APB, RMB, XTE, BWC, BWR, BOD and WPL, taking the types the decoders produce, so that
   every output can be read back by the project's own decoder and compared.
2. **The output guard**: the rules of ADR-0013 as one pure state machine (off by default, per output,
   only engine values, stale input stops output, rate limits, a shared watchdog, cautions, the engine's own
   identity). Every sentence that leaves the engine goes through it.

## Scope

`ingest::nmea0183::encode` (pure functions from values to a sentence, no line end) and `ingest::output`
(the guard; time is an argument, as in SPEC-0020). No I/O, no clock, no thread, no dependency.

Sentences are text without the line end, with the checksum, like the decoders take them. The writer
appends `\r\n`.

## Acceptance criteria

Encoders (`nmea0183::encode`):

1. **Given** a valid APB, RMB, XTE, BWC, BWR, BOD or WPL with every field present, **then** the encoder gives
   a sentence that `validate` accepts, that starts with `$` and the talker given, and that the decoder reads
   back to the same values within the precision of Decision 3 (golden sentences for each, and a property test
   over generated values).
   An APB with a mode indicator is written with it as a fifteenth field; one without keeps its 14.
2. **Given** a field that is absent (`None`), **then** its field in the sentence is empty and the decoder reads
   it back as absent; no absent value becomes zero.
3. **Given** a `Void` APB, RMB, XTE, BWC or BWR, **then** the encoder is an error (`Void`): the engine does not
   say "no data" with a sentence, it stops (Decision 2).
4. **Given** a mode that is not a live fix (`Estimated`, `Manual`, `Simulator`, `NotValid`, `Other`), **then**
   the encoder is an error (`ModeNotLive`): the decoder would read that sentence as void.
5. **Given** a number that is not finite, a distance below zero, or a position or angle that cannot be written
   (Decision 3), **then** the encoder is an error naming the field. It never writes `NaN`, `inf`, a sign where
   none is allowed, or `360.0` for a bearing (a bearing is 0 up to but not including 360, after rounding).
6. **Given** a waypoint name that is empty, longer than 8 characters, or holds a character outside printable
   ASCII or one of `, * $ ! \ ^ ~`, **then** the encoder is an error (`InvalidName`).
7. **Given** a sentence that would be longer than 80 characters (82 with `\r\n`), **then** the encoder is an
   error (`TooLong`); it does not cut a name or drop a field (Decision 4).
8. **Given** the talker of the sentence value and the talker passed, **then** the output has the one passed
   (the engine's own, ADR-0013 rule 3).
9. **Given** a position near a minute or degree boundary, a time near the end of a minute or a day, or a bearing
   that rounds up to 360, **then** the output carries over correctly (59.99995 minutes is the next degree,
   59.999 s is the next minute, 359.96 is 0.0) and the decoder reads it back.
10. **Given** any value the decoder produces from any input, **then** the encoder never panics and what it
    writes decodes again to the same values within the precision of Decision 3 (fuzz target
    `encode_roundtrip`, ADR-0023).

Guard (`output`):

11. **Given** a new guard, **then** every output is disabled and `submit` holds with `Disabled`; nothing is sent
    and no notice is raised.
12. **Given** an enabled output, a fresh value of origin `Engine` and enough time since the last send, **then**
    `submit` sends the sentence the encoder made, with the engine's talker, and records the time.
13. **Given** an origin that is not `Engine` (`Plugin`, `Ai`, `Replay`), **then** `submit` holds with
    `NotEngine`, never calls the encoder and raises `Stopped(Origin)` once.
14. **Given** an input older than `max_age`, **then** `submit` holds with `Stale`, never calls the encoder,
    raises `Stopped(Stale)` once, and the old value is never sent later: there is nothing to resend.
15. **Given** a second value sooner than the output's minimum interval, **then** it is held with `TooSoon`
    without a notice; the interval is counted from the last send, not from the last try.
16. **Given** an output that was stopped and a fresh value, **then** it is sent and `Resumed` is raised once.
17. **Given** an encoder error, **then** the output is held with `Encode(error)` and `Stopped(Invalid)` is
    raised once; nothing is sent.
18. **Given** `tick` and an enabled autopilot output (APB, RMB, XTE, BWC, BWR, BOD) with nothing sent for
    `watchdog` (counted from the enabling when nothing was ever sent), **then** `Stopped(Silent)` is raised once.
    WPL has no watchdog. A disabled output never raises one.
19. **Given** disabling an output, **then** it holds with `Disabled` at once, the notices of that output end
    (no `Stopped` after a deliberate disable) and enabling it again starts the watchdog afresh.
20. **Given** a policy whose talker is not `EC`, `II` or `IN`, **then** `OutputGuard::new` is an error
    (`NotOwnTalker`): the engine does not pretend to be a sensor, an autopilot or any other device
    (ADR-0013 rule 3, Decision 12).
21. **Given** `OutputPolicy::default()`, **then** it carries the numbers of Decision 5.
22. **Mutation score** of the new code is at least 0.85 (ADR-0025).
23. **Given** an enabled output and a sentence from the encoder that is not the one asked for (another
    talker than the policy's, another sentence than the kind's, a wrong checksum, no `$`, a line end or
    space on it, or more than 80 characters), **then** the guard holds it (`Held::Rejected`), raises
    `Stopped(Invalid)`, and the next good sentence resumes the output at once. The guard no longer trusts
    its caller for rule 3 (Decision 10).
24. **Given** a cross-track error that is not zero at the precision of the sentence and has no side to
    steer to, **then** the encoder refuses (`EncodeError::NoDirection`); a zero one may have none
    (Decision 11).
25. **Given** a distance, speed or closing velocity too large for the sentence, **then** the encoder
    refuses (`OutOfRange`) instead of writing a wrong number.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Only the autopilot's sentences, and none from the "other" list.** The plotter says the active leg with
   APB, RMB, XTE, BWC, BWR and BOD, and the waypoint with WPL. It does not encode RMC, GGA, HDG, DBT, MWV: they
   are sensor data, and a plotter that forwards them is the impersonation of ADR-0013 rule 3. Alternative:
   encode them for a user who wants a gateway. Trade-off: one more feature against a second way for an old
   value to reach the helm; a gateway is a different product. Cost if wrong: new encoders, each with its own
   spec and sources (#150).
2. **No void sentences: the output stops.** A device that has no data does not send `APB,V,V`; it sends
   nothing, and says so with a notice (ADR-0013 rule 4). Alternative: send a void sentence when stopping, so
   that an autopilot can tell "plotter alive, no data" from "plotter dead". Trade-off: the void sentence is
   itself a repeat of an old statement made at a new time; an autopilot with a watchdog of its own (all of
   them) treats silence as the fault it is, and some old autopilots read `V` loosely. Recommendation: silence.
   Cost if wrong: one encoder branch and one criterion.
3. **Precision.** Bearings one decimal of a degree (0.1 degree, an autopilot steers to a degree at best),
   distances three decimals of a nautical mile (1.85 m, finer than a position fix on a boat), closing velocity
   one decimal of a knot, positions four decimals of a minute (0.19 m, the decoder reads any number), time
   hundredths of a second. Rounding is to nearest, and carries into the next unit instead of writing `60`.
   Alternative: the two-decimal fields many devices print. Trade-off: the sentence is one or two characters
   longer (it counts against the 80, Decision 4) against a cross-track error that is 18 m coarser. As the code
   grows: a number that must be finer is one format string.
4. **Strict on output, lenient on input.** The decoders accept sentences up to 256 characters (SPEC-0002);
   the encoders refuse to write more than 80 (82 with `\r\n`, the limit of the standard; many vendors exceed
   it, which is why the input limit is high) and names longer than 8 characters. A fully populated RMB is 80
   characters with two names of 6 characters and 84 with two of 8; a BWC with one name of 8 characters is 82.
   Then the encoder says `TooLong` and nothing is sent. Dropping a decimal from every number would make them
   fit (about 6 characters of an RMB), at the price of Decision 3's precision. Alternative: write a long
   sentence. Trade-off: an autopilot that stops reading at 82 characters would read a cut sentence with a bad
   checksum, or none, against a waypoint with a long name that does not reach the autopilot; the user fixes
   that by naming a waypoint with 8 characters. Cost if wrong: one constant.
5. **The numbers of the guard.** `max_age` 2 s: positions arrive at 1 Hz and a plotter computes at the same
   rate, so one missed fix is tolerated and two are not; autopilots steer at a second's scale, and 2 s of a boat
   at 10 knots is 10 m. `watchdog` 5 s: five missed seconds of an output that should run at 1 Hz; shorter would
   raise a caution for a busy engine's one slow cycle. Minimum intervals: 1 s for the autopilot sentences (1 Hz
   is what they are specified for; a faster rate floods a 4800 baud line: seven sentences of 70 characters
   are 490 characters, 1 s of a line at 4800), 10 s for WPL (it changes when the active waypoint does). These are
   the defaults of `OutputPolicy`; the engine may change them. As the code grows: a per-output setting is a
   field. Cost if wrong: a number.
6. **Replay and simulation never reach the boat.** `Origin::Replay` is refused like `Plugin` and `Ai`. A
   user who replays a log (SPEC-0020) must not steer a real autopilot with yesterday's course. Alternative:
   a setting to allow it, for a test bench. Trade-off: a bench needs a different build or the origin set
   to `Engine` in a test; a boat that steers from a replay is a hazard. Cost if wrong: one match arm.
7. **The origin is stated by the caller.** The guard cannot know where a value came from; it refuses what
   the caller says is not the engine's. The real boundary is the dependency rule (`tools/check-deps.py`):
   code that computes AI or plugin values has no path to this module except through the engine. A type that
   only the engine can construct would make rule 1 a compile error; that is in #150, not here, because it
   needs the engine's value types, which do not exist yet. Cost if wrong: the guard's argument changes.
8. **Where the code is.** `ingest` holds the decoders, the encoders belong beside them (the round trip is the
   test), and the guard is NMEA-neutral logic that will serve Signal K and NMEA 2000 too (#150). Alternative: a
   crate `output`. Trade-off: one more crate and its boundary rules now against moving a file later; a core
   crate stays pure either way (ADR-0014). Cost if wrong: a file move and one `use`.
9. **Talker `EC`.** The engine says it is an electronic chart system (the talker of an ECDIS, gpsd's table of
   talker IDs). Alternatives: `II` (integrated instrumentation) or `IN` (integrated navigation), which some
   autopilots accept and some filter. Trade-off: `EC` is what a plotter is; an autopilot that listens only to
   `GP` and `II` would ignore it, and the user sets another talker in the policy. Cost if wrong: a default.
10. **The guard checks the sentence it is given.** A review found that the guard sent whatever the
    caller's encoder returned, so rule 3 (own talker) held only if the caller behaved. Now the guard sends
    only a sentence that starts with `$`, the policy's talker and the kind's formatter, passes `validate`
    with no line end, and has at most 80 characters; anything else is `Held::Rejected` and stops the output
    (`Invalid`). Alternative: make the sentence a type that only the encoders can build (#150); that is the
    full answer and costs an API change in the encoders and the guard. Trade-off: this check is a few
    comparisons per send and catches the plain mistakes (wrong talker or sentence, a hand-built string),
    not a caller that lies about the origin or the age (Decision 7). Recommendation: as written, and
    the type in #150. Cost if wrong: a check that a later type makes redundant.
11. **No side, no cross-track error on output.** A sender may leave the side out and the decoder keeps
    that as it is; the engine does not: `0.250,,N` leaves an autopilot to choose a side, and the wrong one
    steers the boat away from the track. Alternative: write it as the decoder read it, so that every decoded
    sentence encodes back. Trade-off: the round trip fails for such a sentence (the test of criterion 10
    skips it) against an autopilot that could steer the wrong way. Recommendation: refuse. Cost if wrong: an
    output that is missing when the side is genuinely unknown, which is the safe failure.
12. **The talkers allowed are listed, not the ones refused.** `EC` (electronic chart system), `II`
    (integrated instrumentation) and `IN` (integrated navigation) are the ones Decision 9 weighs; all
    describe a plotter. The first version refused 16 sensor and autopilot talkers, so `SI`, `YX` or `RA`
    passed. Alternative: extend that list, which misses the next one. Cost if wrong: an autopilot that
    listens only to `GP` cannot be served, which rule 3 of ADR-0013 rules out anyway.
13. **Each autopilot output has its own watchdog timer; the time and the rule are shared.** ADR-0013 rule 2
    says that they "share the autopilot output watchdog". One timer fed by every output would let an XTE
    that still goes out hide an APB that has stopped, and the helm may be steering by the APB. Alternative:
    one timer, one caution for all. Trade-off: up to six cautions when everything stops at once, which
    whoever shows them can group, against a stop that nobody is told about. Recommendation: one timer for
    each output. Cost if wrong: one field in the guard.

## Design

No UI. Public: `nmea0183::encode::{apb, rmb, xte, bwc, bwr, bod, wpl, EncodeError, MAX_OUTPUT_LEN}`,
`Talker::new` and `Talker::ECDIS`, `WaypointId::for_output`, and `output::{OutputGuard, OutputPolicy,
OutputKind, Origin, Decision, Held, Notice, StopReason, Outcome, PolicyError}`.

`submit(now, kind, origin, age, encode)` takes the encoder as a closure, called only when everything else
allows the send, so a held output costs no formatting and an encoder cannot be asked to speak for a stale value.

## Budgets

None of `goals/budgets.toml` applies. Encoding is a handful of formats; nothing here is on a hot path.

## Tests

See `crates/ingest/src/nmea0183/encode/tests.rs` and `crates/ingest/src/output/tests.rs`.

| Criterion | Test module |
| --- | --- |
| 1 to 9, 24, 25 | `encode::tests` |
| 10 | fuzz target `encode_roundtrip`, and the same check in `crates/ingest/tests/encode_roundtrip.rs` |
| 11 to 21, 23 | `output::tests` |

## Out of scope

Tracked together in #150:

- The write path of a connection, the engine computing the values, enablement settings and the caution in
  the UI.
- NMEA 2000 navigation PGNs and Signal K output.
- Other sentences (Decision 1) and a type-level guarantee for rule 1 (Decision 7).

## Sources

Public references only (ADR-0026).

- gpsd's NMEA page (gpsd.io/NMEA.html): the table of talker IDs (`EC` is an ECDIS, `AP` an autopilot, `GP`
  and the other sensor talkers) and the 82-byte limit including `$` and `\r\n`.
- The field layouts of APB, RMB, XTE, BWC, BWR, BOD and WPL are the ones SPEC-0013 recorded from its own
  sources; the encoders write the fields the decoders read, in the same order.
- The rest is this project's own design and is argued above.
