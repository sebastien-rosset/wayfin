# SPEC-0168: The time offset of the instruments

- **Charter job:** Monitor, Navigate
- **Issue:** #571
- **Decision records:** ADR-0013 (the store, outputs), ADR-0014
- **Builds on:** SPEC-0007 (ZDA), SPEC-0037 and SPEC-0154 (PGN 129033), SPEC-0155 (local time), SPEC-0165 (serving
  Signal K)

## User story

As a sailor whose instruments have a time offset set, I want to know what they say it is, without it
changing the clock I chose in the app.

## What is settled

| Question | Answer |
| --- | --- |
| Does `engine-api` offer a received offset? | Yes, that of NMEA 2000 PGN 129033, as a value like any other |
| Does it offer the zone of a ZDA? | No |
| Does a received offset set the display zone? | No |
| Is the chosen offset sent to instruments? | No |

## The value

`environment.time.timezoneOffset`, the path Signal K has for the boat's offset, holds **seconds that local
time is ahead of UTC** (east positive), from the local offset of 129033. It has a source and an age, and a
client reads and subscribes to it as to any value. It is what an instrument says, not what the app shows:
SPEC-0155 is unchanged.

Signal K writes this path as a number `(-)hhmm`
([schema](https://www.npmjs.com/package/@signalk/signalk-schema), `-400` is four hours behind). The engine's
Signal K server (SPEC-0165) converts to that, so UTC+5:30 is served as `530` and UTC-3:30 as `-330`.

## The sign

**129033 is east positive.** [canboat](https://canboat.github.io/canboat/canboat.html) gives the field a unit
and no sign. A public recording does: `third-party-data/nmea2000/signalk-server/samples/aava-n2k.data` has
`+180` minutes at 59.72° N 24.74° E in August 2014, where local time was UTC+3.

**A ZDA's zone is not safe to read.** Manufacturers' manuals say it is the hours added to local time to
give UTC, so negative east (SPEC-0007 criterion 21). But the
[Yacht Devices NMEA 0183 gateway manual](https://www.yachtd.com/downloads/ydng03.pdf) shows its log with
`$--ZDA,042446.97,10,05,2016,02,00` at 55° N 15° E in May, where local time was UTC+2. A receiver that
does not know its zone sends `00,00`. So the sign cannot be told from the sentence, and it is not offered.
The decoder of SPEC-0007 is unchanged.

## Acceptance criteria

1. **Given** a 129033 with a local offset of +180 minutes, **then** `environment.time.timezoneOffset` holds
   10800, and one of -210 minutes holds -12600, with the device as its source.
2. **Given** a 129033 whose local offset is absent, a sentinel, below -720 or above 840 minutes, **then**
   there is no entry. Its date and time are taken as before (SPEC-0154).
3. **Given** a 129033 with an offset and no date or time, **then** the offset is still taken.
4. **Given** no new 129033 for 5 s, **then** the value is stale, as the date and time of that message are.
5. **Given** a ZDA with any local zone, **then** there is no entry.
6. **Given** any value of the path, **then** the display zone, its offset, the engine's date and everything
   recorded are unchanged.
7. **Given** the Signal K server, **then** 10800 is served as `300`, -12600 as `-330` and 0 as `0`.
8. **Given** any display zone and any connection settings, **then** the engine writes no 129033 and no ZDA.

## Design

One row in the NMEA 2000 mapping, and the conversion where the Signal K server writes values. No screen:
a head shows the value once it has a design. No dependency is added.

## Budgets

No entry of `goals/budgets.toml` changes.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5 | `ingest::mapping::n2k::tests::datetime` | unit, table-driven |
| 6, 8 | `crates/engine/tests` | integration, replayed input |
| 7 | `crates/signalk/tests` | integration |

## Out of scope

- Implementing this spec: #638.
- Rejected: sending the chosen offset, as PGN 129033 or in a ZDA (Decision 1).
- Rejected: a display zone that follows the instruments. An instrument whose offset was never set says 0,
  which cannot be told from UTC chosen on purpose.
- Reading the offset from Signal K input, with the rest of that input: #70.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them as written.

1. **The chosen offset is not sent.** Alternative: send PGN 129033 with it, switched on for each output, so
   that instruments show the app's clock and follow it when the zone changes. Trade-off: ADR-0013 rule 1
   allows values computed from sensor data and routes, and relayed ones, so an offset that comes from a
   setting needs a change to it. Our 129033 would be a second one beside the GNSS's. Raymarine lists the PGN
   as received ([Raymarine](https://docs.raymarine.com/81432/en-US/latest/NMEA2000PGNSupport-946047B8.html)),
   but I found nothing that says they set their clock from its offset. Recommendation: do not send; the crew
   sets the instruments' offset as they do today. If you want one clock on board from the app, the next step
   is a test on real displays. Cost if wrong: a change to ADR-0013 and one output setting; nothing here is
   undone.
2. **A ZDA's zone is not offered.** Alternative: read it as the manuals say. A sender like the one above
   would then be wrong by twice its offset, four hours at UTC+2. Recommendation: do not offer it. Cost if
   wrong: a boat with only NMEA 0183 cannot see its instruments' offset in the app.
3. **The store holds seconds.** Alternative: Signal K's `hhmm` number, which needs no conversion when
   served but is not a quantity (`530` less `-330` means nothing), against SI units inside (ADR-0013).
   Cost if wrong: one conversion moves.
4. **Offsets outside -720 to 840 minutes are refused**, the range of `display.time_offset` (SPEC-0155) and
   of the zones in use. The typed decoder keeps its wider ±24 h. Cost if wrong: one number.
