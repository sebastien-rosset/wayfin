# SPEC-0113: Warn when the transponder says another MMSI

- **Charter job:** Monitor
- **Owner:** maintainer
- **Decision records:** ADR-0027
- **Issue:** #272
- **Builds on:** SPEC-0066 and 0072 (own transmissions), SPEC-0076 (`vessel.mmsi`), SPEC-0099, SPEC-0104

## User story

As a skipper, I want to know if the number I set is not the one my transponder sends, since one of them is
wrong and others may see me under a number that is not mine.

## Behaviour

With `vessel.mmsi` set and an own transmission (VDO, or an own transmission on NMEA 2000) that carries
another valid MMSI, one alert: kind `ais.own-mmsi-mismatch`, warning, subject own vessel, origin `ais`,
values `set` and `sent`. It ends when the transponder sends the set number or the setting changes to agree or
is removed. A transponder silent for 20 minutes makes it *unknown*. An MMSI of 0 or of a beacon range is
ignored, as today. The set number goes on being used. `engine-api` and the command-line tool get it as any
alert.

## Acceptance criteria

1. **Given** a set MMSI and a VDO with another, **then** one warning with both numbers, however often it repeats.
2. **Given** the same on NMEA 2000, **then** the same.
3. **Given** then the set number is heard, **then** the condition ends.
4. **Given** no set MMSI, or an equal one, **then** nothing.
5. **Given** 20 minutes of silence, **then** unknown.
6. **Given** two transponders, one agreeing and one not, **then** the alert stays.
7. **Given** 0 or a beacon number, **then** nothing.
8. **Given** a disagreeing transponder that falls silent while another agrees, **then** unknown, not ended.
9. **Given** the connection of a disagreeing transponder taken away, **then** the condition ends.

## Budgets

No new entry.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1, 3 to 9 | `navcore::own_mmsi::tests` | unit, manual clock |
| 1, 2, 9 | `engine::inputs::tests` | from sentences and messages |

## Out of scope

Programming the transponder; how a screen shows it.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A warning, as the issue says.** Unacknowledged for 5 minutes it becomes an alarm (SPEC-0100), loud for a
   setting mistake. Alternative: caution. Recommendation: warning, since it affects how others see the boat.
2. **`vessel.mmsi` is read when the engine starts**, as today, so "the setting changes" takes a restart.
   Alternative: follow settings live, which SPEC-0108 needs anyway; this then gains it for free.
