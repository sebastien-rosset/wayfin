# SPEC-0153: The date and time from NMEA 2000

- **Charter job:** Navigate, Monitor
- **Issue:** #561
- **Builds on:** SPEC-0064 (NMEA 2000 values in the store), SPEC-0068 (`navigation.datetime`)

## User story

As a sailor whose boat has only NMEA 2000, I want the app to know the date and time my GNSS says, so
that my instruments get a time of arrival.

## The rows

They fill `navigation.datetime`, fresh for 5 s, after the NMEA 0183 sentences as every NMEA 2000 row is.

| PGN | Field | Rank |
| --- | --- | --- |
| 129029 | date and time of the fix | 1 |
| 126992 | system time | 2 |
| 129033 | time and date | 3 |

## Acceptance criteria

1. **Given** any of the three with a date and a time, **then** `navigation.datetime` holds that instant, to
   the millisecond. The local offset of 129033 is not used.
2. **Given** no date, no time or a leap second (86400 s or more), **then** there is no entry.
3. **Given** a 129029 whose method is not live, **then** its date and time are "no valid data", and so is a
   126992 of that device, as its rapid position is.
4. **Given** a 126992 whose source is a local crystal clock, **then** there is no entry.
5. **Given** several of them fresh, **then** 129029 is taken before 126992, and that before 129033.

## Decisions

1. **The GNSS fix first.** It says whether it is live. 126992 comes before 129033 because it says where its
   time is from and is sent every second. Cost if wrong: two ranks.
2. **A local crystal clock is not used.** It may never have been set, and a wrong date makes a wrong time of
   arrival. A boat with a position has a GNSS, which says the time too. Alternative: use it last. Cost if
   wrong: no time of arrival on a boat whose only time is such a clock.
3. **129029 and 129033 name no source of time**, so theirs is taken as it is.

## Tests

| Criterion | Test module |
| --- | --- |
| 1 to 5 | `ingest::mapping::n2k::tests::datetime` |

## Out of scope

Judging whether a date is plausible (#120), and the local offset.
