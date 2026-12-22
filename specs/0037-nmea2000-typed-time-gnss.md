# SPEC-0037: NMEA 2000: typed decoders for time and GNSS position

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (SI inside), ADR-0014, ADR-0026

## User story

As the code that feeds the navigation state, I want the UTC time, the local time offset, the GNSS fix and the
quality of that fix that a receiver sends over NMEA 2000 as plain values, so that the position, the clock and
the "how good is this fix" shown to the crew come from the same typed values as the other PGNs, and a time,
a position or a dilution that is missing or impossible is never shown as a number.

## Coverage goal

Part of #81, third group. SPEC-0028, SPEC-0035 and SPEC-0036 typed the navigation, environment and power
PGNs; this spec does the same for four PGNs of #81:

| PGN | Name | Value |
|---|---|---|
| 126992 | system time | `SystemTime` |
| 129033 | time and date | `TimeDate` |
| 129029 | GNSS position data (fast packet) | `GnssPosition` |
| 129539 | GNSS DOPs | `GnssDops` |

The satellites in view (129540) and the other PGNs of #81 follow in later specs. The time a message was
received is `Message.time` (SPEC-0024) and is not part of these values: a time here is what the sender says.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the four numbers
   (when `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **UTC.** `UtcStamp { days, seconds }`: `days` is the number of days since 1970-01-01 and `seconds` the
   seconds since midnight, each `None` when the field is unknown, out of range or reserved. `seconds` is
   from 0 up to but not including 86401 (the database's range, which admits a leap second); a larger
   value is `None` (Decision 2). `unix_seconds()` is `days * 86400 + seconds` when both are known, else
   `None`.
3. **126992.** `SystemTime { sid, source, utc }`: `source` is a `TimeSource` naming the six codes of the
   database's `SYSTEM_TIME` (GPS, GLONASS, radio station, local caesium, rubidium and crystal clock); a code
   not in the table is `None`. `sid` is the number as sent (criterion 8 for the values a byte reserves).
4. **129033.** `TimeDate { utc, local_offset }`: `local_offset` in seconds, signed, as sent (a multiple of
   60); a magnitude above 24 hours is `None` (Decision 3).
5. **129029.** `GnssPosition { sid, utc, position, altitude, gnss_type, method, integrity, satellites, hdop,
   pdop, geoidal_separation, reference_stations }`:
   - `position` is a `geodesy::Position` when both coordinates are known and in range (as for 129025);
   - `altitude` and `geoidal_separation` in metres; an altitude beyond 100 km either way is `None`
     (Decision 4);
   - `gnss_type` a `GnssType` (the nine of the database's `GNS`: GPS, GLONASS, GPS+GLONASS, GPS+SBAS/WAAS,
     GPS+SBAS/WAAS+GLONASS, Chayka, integrated, surveyed, Galileo), `method` a `GnssMethod` (the nine of
     `GNS_METHOD`: no GNSS, GNSS fix, DGNSS fix, precise GNSS, RTK fixed integer, RTK float, estimated
     (dead reckoning), manual input, simulate mode) and `integrity` a `GnssIntegrity` (the four of
     `GNS_INTEGRITY`: no integrity checking, safe, caution, unsafe);
   - `satellites` the number of satellites used, `hdop` and `pdop` dimensionless; a negative dilution is
     `None` (Decision 5).
6. **Reference stations.** `reference_stations` is one `ReferenceStation { station_type, id,
   age_of_correction }` per repetition of the message, in order: `station_type` a `GnssType`, `id` the
   station number, `age_of_correction` in seconds. A repetition whose fields are all unknown stays in the
   list (Decision 6); the list holds at most what `pgn::decode` returns (255) and at most what the payload
   holds.
7. **129539.** `GnssDops { sid, desired_mode, actual_mode, hdop, vdop, tdop }`: the modes are a `GnssMode`
   (1D, 2D, 3D, auto: the four of `GNSS_MODE`; the codes 4 to 6 are not in the table and are `None`); the
   dilutions follow criterion 5.
8. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from
   a short payload, is `None`; never zero, never the last value. A latitude or longitude that is out of range
   makes the position `None`, not a clamped one.
9. **No fix is not decided here.** A position is kept whatever `method` says; a consumer that wants only a
   real fix tests `method` (Decision 7).
10. Values are checked against the vendored definitions: each test builds the payload from the database's bit
    layout (`pgn::definitions`), not from a second copy of it.
11. The `n2k_typed` fuzz target covers the four numbers: every number it returns is finite, every position is
    in range, every dilution is not negative and every time is inside the ranges of criteria 2 and 4.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The date and the time are days since 1970 and seconds since midnight, not a calendar date.** Now:
   `UtcStamp` with two numbers and `unix_seconds()`. Alternative: the `Date` and `UtcTime` of
   `nmea0183::parse`, or a year, month and day. Trade-off: a calendar date needs the civil-from-days
   arithmetic written and tested here, the 0183 `Date` holds years 1980 to 2079 and the 16-bit day count
   reaches 2149, and the consumers that want a clock (the store, #121) want a single instant anyway; two
   numbers lose nothing and add no arithmetic. Recommendation: days and seconds. Cost if wrong: a
   conversion function added later, the fields stay.
2. **A time of day up to 86401 seconds is kept.** The database's range for the field is 0 to 86401, which
   leaves room for a leap second. Alternative: refuse anything from 86400. Trade-off: refusing it drops a
   valid time once per leap second; keeping it makes `unix_seconds()` of that second equal the next
   midnight. Recommendation: keep up to but not including 86401. Cost if wrong: one comparison.
3. **A local offset of more than 24 hours either way is absent.** The field is 16 bits of minutes, so it
   reaches 546 hours; real offsets are within about 14 hours either way. Alternative: no check, as for
   temperatures in SPEC-0035 Decision 3. Trade-off: a time zone is bounded by the planet, so 24 hours is a
   limit that no device can legitimately pass, unlike a temperature. Recommendation: refuse. Cost if wrong:
   one constant.
4. **An altitude beyond 100 km either way is absent.** The database gives the three 64-bit fields (the two
   coordinates and the altitude) no unknown value, so the most positive raw value would be read as 9.2e12 m.
   Alternative: no bound. Trade-off: the latitude and longitude are already refused by the range of a
   position; the altitude has nothing to refuse it, and 100 km is far above a vessel and far below any
   raw value that matters. Recommendation: bound it. Cost if wrong: one constant; a balloon or a satellite
   is not a vessel.
5. **A negative dilution is absent; there is no upper bound.** The fields are signed (the database's
   choice) but a dilution of precision is a ratio of at least 1 in practice and never negative. Alternative:
   keep the sign as sent. Trade-off: a negative value is a sender fault and showing it as a number is
   showing a wrong reading as right; an upper bound would be a guess about every receiver. Recommendation:
   refuse the negative only. Cost if wrong: one comparison.
6. **The reference stations are a list that keeps unknown repetitions.** The message counts them and the
   count is what the sender says; a list that dropped an entry with nothing known would disagree with the
   count. Alternative: drop the empty ones. Trade-off: keeping them costs a few `None`s; dropping them
   hides how many the sender announced. Recommendation: keep. Cost if wrong: a filter.
7. **Named enums for the lookups, and the fix method is not interpreted.** SPEC-0035 Decision 1 gave the
   reasons for naming a source; a `method` of "no GNSS" next to a position is a sender's statement the
   consumer must see, not one this layer should use to drop the position. Alternative: drop the position
   when the method is "no GNSS". Trade-off: dropping it hides the sender's own words; keeping it asks the
   store (#121) to decide, once, with the 0183 `FixQuality`. Recommendation: keep. Cost if wrong: one `if`.
8. **Four PGNs in one pull request.** The repository's rule is one spec item per pull request; the four
   share the UTC helper, the sid and the table of the GNSS lookups, as the nine of SPEC-0028 did. Cost if
   wrong: split the pull request.

## Design

No UI. `ingest::n2k::typed::gnss`, re-exported from `ingest::n2k::typed`: the structs `UtcStamp`,
`SystemTime`, `TimeDate`, `ReferenceStation`, `GnssPosition`, `GnssDops`, the enums `TimeSource`, `GnssType`,
`GnssMethod`, `GnssIntegrity`, `GnssMode` (each with `from_code`) and one function per PGN. The helpers of
SPEC-0028 (`number`, `code`, `position_in_range`) are shared.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/gnss/tests.rs`: for each PGN a payload built with `pgn::definitions` and checked in SI; every code
of the five lookups; the unknown, out-of-range and reserved values of every field; short payloads; the limits
of the time (just inside, just outside), the offset and the altitude; the repetitions (none, one, several,
a count larger than the payload, an empty repetition); the position at its limits and beyond; the
`unix_seconds` of a known date; a loop over every PGN number for panics (the one of SPEC-0028 covers these).
The existing test `a_number_outside_the_table_is_not_typed` named 129029 as an untyped number; it is changed
to name 129540, which stays untyped, because 129029 is now typed (the same change SPEC-0036 made for 127489).

## Out of scope

- The satellites in view (129540) and the remaining PGNs of #81: later specs, listed in #81.
- Names for the other lookups of the database: #161.
- Mapping into the store, with the time and the source: #121.

## Sources

The vendored canboat 9.2.0 database: the field layouts of the four PGNs and the lookup tables `SYSTEM_TIME`,
`GNS`, `GNS_METHOD`, `GNS_INTEGRITY` and `GNSS_MODE` (legal question in SPEC-0026 Decision 6). No NMEA
standard was read or copied.
