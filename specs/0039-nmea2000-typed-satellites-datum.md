# SPEC-0039: NMEA 2000: typed decoders for the satellites in view and the datum

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013 (SI inside), ADR-0014, ADR-0026

## User story

As the code that feeds the navigation state and the monitoring views, I want the satellites a GNSS receiver
sees (which, how high, how strong, and whether each is used in the fix) and the datum its positions are
given in as plain values, so that a crew can see why a fix is poor and a position is never compared with a
chart in another datum without anyone knowing, and a value that is missing or impossible is never shown as a
number.

## Coverage goal

Part of #81, fifth group. SPEC-0037 typed the position, the time and the dilutions of a GNSS receiver; this
spec does the satellites and the datum:

| PGN | Name | Value |
|---|---|---|
| 129540 | GNSS satellites in view (fast packet, repeating) | `SatellitesInView` |
| 129044 | datum (fast packet) | `Datum` |

The sentence-side equivalent of the satellites is the GSV sentence (SPEC-0016, SPEC-0032).

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the two numbers
   (when `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **129540.** `SatellitesInView { sid, range_residual_mode, announced, satellites }`:
   - `range_residual_mode` a `RangeResidualMode` (the two of the database's `RANGE_RESIDUAL_MODE`: the
     residuals were used to calculate the position, or were calculated after it);
   - `announced` the number of satellites the message says it holds, as sent;
   - `satellites` one `Satellite` per repetition, in order, at most `announced`, at most what the payload
     holds and at most 255 (what `pgn::decode` returns); a repetition whose fields are all unknown stays
     (Decision 2).
3. **A satellite.** `Satellite { prn, elevation, azimuth, snr, range_residual, status, system }`:
   `prn` the number as sent; `elevation` an angle within a quarter turn either way (Decision 1); `azimuth`
   in [0, 2π); `snr` in decibels as sent (Decision 3); `range_residual` in metres; `status` a
   `SatelliteStatus` (the six of `SATELLITE_STATUS`: not tracked, tracked, used, and each with a
   differential correction); `system` a `GnssSystem` (the five of `GNSS_SYSTEM`: GPS, GLONASS, Galileo,
   BeiDou, QZSS). A PRN alone is not unique across systems: a consumer pairs it with `system`.
4. **129044.** `Datum { local_datum, delta_latitude, delta_longitude, delta_altitude, reference_datum }`:
   the two datum codes as text of up to four characters without padding, `None` when the field is empty or
   missing and never interpreted (Decision 4); the deltas are the offsets from the reference datum:
   latitude within a quarter turn and longitude within half a turn either way, as angles, and the altitude
   in metres.
5. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from
   a short payload, is `None`; never zero, never the last value. A code not in a lookup's table is `None`.
6. Values are checked against the vendored definitions: each test builds the payload from the database's bit
   layout (`pgn::definitions`), not from a second copy of it.
7. The `n2k_typed` fuzz target covers the two numbers: every number it returns is finite, every angle is in
   its range and the list is at most 255 long.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **An elevation beyond a quarter turn is absent.** The database's range is half a turn either way, but a
   satellite is never more than 90 degrees from the horizon. Alternative: keep the database's range.
   Trade-off: the wider range shows a sender fault as a plausible number; the narrower one costs one
   comparison. Recommendation: a quarter turn, with the rounding slack of SPEC-0028. Cost if wrong: one
   constant.
2. **The list keeps repetitions with nothing known, and the announced count is separate.** The count is what
   the sender says; the list is what the payload holds, and the two can differ when a message is cut short
   or a sender is wrong. Alternative: drop empty entries, or return only the list. Trade-off: dropping hides
   how many the sender announced; the count next to the list shows a cut-short message. Recommendation:
   keep both. Cost if wrong: a filter.
3. **The signal-to-noise ratio is in decibels as sent, with no range check.** The database's range is
   plus or minus 327 dB, which no receiver reaches, but nothing sourced says where to cut. Alternative: a
   limit (for example 0 to 100 dB). Trade-off: a limit chosen here is a guess about every receiver.
   Recommendation: none. Cost if wrong: a limit added later.
4. **Datum codes are text, not interpreted.** The database says the first three characters are an IHO datum
   identifier and the fourth a subdivision, but gives no table of identifiers, and no allowed source here
   does. Alternative: split the code into two fields now. Trade-off: a split with no table adds a claim and
   no use; comparing the text with a known code ("W84") is what a consumer needs. Recommendation: text.
   Cost if wrong: a split later.
5. **Named enums for the four lookups.** SPEC-0035 Decision 1 gave the reasons. Cost if wrong: a variant
   renamed.
6. **Two PGNs in one pull request.** Both are GNSS receiver messages and share the repetition helper of
   SPEC-0037. Cost if wrong: split the pull request.

## Design

No UI. `ingest::n2k::typed::satellites`, re-exported from `ingest::n2k::typed`: the structs `SatellitesInView`,
`Satellite` and `Datum`, the enums `RangeResidualMode`, `SatelliteStatus` and `GnssSystem` (each with
`from_code`) and one function per PGN. The helpers of SPEC-0028 and SPEC-0037 (`number`, `code`,
`signed_angle`, `unsigned_angle`, `byte`, `lookup`, the repetition reader) are shared.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/satellites/tests.rs`: for each PGN a payload built with `pgn::definitions` and checked in SI; every
code of the three lookups and the codes beyond them; the unknown, out-of-range and reserved values of every
field of a satellite and of the datum; the angle limits; the repetitions (none, one, several, a count larger
than the payload or smaller, an unknown count, an empty repetition, a huge count); the text with padding,
empty and cut short; a loop over every PGN number for panics.

## Out of scope

- The table of IHO datum identifiers: no allowed source; the text is kept as sent.
- The remaining PGNs of #81, listed there.
- Mapping into the store: #121.

## Sources

The vendored canboat 9.2.0 database: the field layouts of the two PGNs and the lookup tables
`RANGE_RESIDUAL_MODE`, `SATELLITE_STATUS` and `GNSS_SYSTEM` (legal question in SPEC-0026 Decision 6). No NMEA
standard was read or copied.
