# SPEC-0126: Warn when a receiver's positions are not WGS84

- **Charter job:** Navigate
- **Owner:** maintainer
- **Decision records:** ADR-0013, ADR-0014, ADR-0027
- **Issue:** #444
- **Builds on:** SPEC-0039 (PGN 129044), SPEC-0099 and 0104 (alerts), SPEC-0113 (the same life for an
  alert about what a sender says), SPEC-0118 (DTM), SPEC-0125 (PGRMM)

## User story

As a skipper, I want to know when a receiver gives its positions in another datum than WGS84, because
they are then drawn in the wrong place on the chart, possibly by hundreds of metres.

## Behaviour

Three messages name the datum a sender's positions are in: DTM and Garmin's PGRMM on NMEA 0183, and PGN
129044 on NMEA 2000. A sender is the source of such a message (connection, talker and sentence, or
connection, device and PGN).

**What counts as WGS84.** The name, without its spaces and in upper case, is `WGS84`, or it is at most
four characters that start with `W84` (the code, and its subdivision in PGN 129044). Any other name is
another datum. An empty or absent name says nothing and changes nothing.

**The alert.** For each sender that names another datum:

| Field | Value |
| --- | --- |
| kind | `gnss.datum-not-wgs84` |
| priority | caution |
| subject | the sender |
| origin | the engine, `datum` |
| text | the name as sent |
| values | `latitudeOffset` and `longitudeOffset` (radians, north and east positive) and `altitudeOffset` (metres), each if the message has it |

It **ends** when that sender names WGS84, or a change of connections or an NMEA 2000 address claim takes
the sender away. It is **unknown** when the sender has named no datum for 5 minutes; naming the other
datum again makes it active.

**The positions** are stored, selected and shown as they are today. Nothing is corrected.

**Clients** get it as any alert. The command-line tool's line for it also gives the name:
`caution gnss.datum-not-wgs84 source nmea0183:gps:GPDTM (datum P90)`.

At most 64 senders of another datum are remembered; a further one is left out until one of those ends.

## Acceptance criteria

1. **Given** a DTM whose local datum is not W84, **when** it arrives once or many times, **then** there is
   one caution with the sender as subject, the code as text and the offsets it has.
2. **Given** a PGN 129044 whose local datum is not W84, **then** the same, with the device as sender.
3. **Given** a PGRMM with a name other than `WGS 84`, **then** the same.
4. **Given** `W84`, `W840`, `WGS 84` or `WGS84`, **then** nothing is raised.
5. **Given** an empty or absent name, **then** nothing is raised, and a live alert stays as it is.
6. **Given** the alert, **when** the same sender names WGS84, **then** its condition ends.
7. **Given** two senders of which one names another datum, **then** what the other says changes nothing;
   two that name other datums give two cautions.
8. **Given** the alert, **when** the sender names no datum for 5 minutes, **then** the condition is
   unknown, and the other datum heard again makes it active.
9. **Given** the sender's connection removed, or an NMEA 2000 address claim that renames it, **then** the
   condition ends.
10. **Given** a position from a sender that named another datum, **then** the store has and selects it as
    before.
11. **Given** more than 64 senders of other datums, **then** 64 are remembered and nothing panics.
12. **Given** the alert, **then** the command-line tool's line names the datum.
13. **Given** a datum name with control or direction-changing characters, **then** that line leaves them
    out.

## Budgets

No new entry. Work is done only when a datum message arrives, and once per tick over at most 64 senders.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 3 | `ingest::receive::tests`, `engine::inputs::tests::datum` | unit, from sentences and messages |
| 4 to 8, 11 | `navcore::datum::tests` | unit, manual clock |
| 9, 10 | `engine::inputs::tests::datum` | unit |
| 12, 13 | `cli::report::tests` | unit |

No new parser is added; `nmea0183_parse` and the NMEA 2000 targets already cover the three messages.

## Out of scope

- Converting positions from another datum to WGS84: #473.
- The datum of a position in a DSC call: #474.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The positions stay.** Alternative: withhold the positions of such a sender. Trade-off: withholding
   keeps a wrong place off the chart, but a boat with one receiver then has no position, anchor watch or
   collision assessment, and one with two fails over without the store knowing why. Recommendation: keep
   them and say so. Cost if wrong: positions off by up to hundreds of metres are used by someone who has
   seen, or missed, a caution.
2. **A caution, as the issue says.** Alternative: a warning, which makes a sound every 60 s and becomes an
   alarm if nobody acknowledges it for 5 minutes. Trade-off: a caution is silent, so it can be missed
   when the offset is large; a warning would also raise an alarm for a datum that is only a metre or two
   from WGS84. Recommendation: caution until there is a screen that shows it next to the position. Cost if
   wrong: a late discovery of an offset; the change is one line.
3. **Every other datum counts, close ones too.** NAD83 differs from WGS84 by about 1 to 2 m in North
   America ([NGS](https://www.ngs.noaa.gov/CORS/Articles/SolerWGS84%28G1674%29-to-NAD83%282011%29.pdf)),
   and gpsd's recordings hold `$PGRMM,NAD83` nine times. Alternative: a list of names that pass.
   Trade-off: a list needs sourced codes and limits, and no allowed source here has a table of the codes
   (SPEC-0039). Recommendation: no list. Cost if wrong: a needless caution on a boat set to NAD83.
4. **PGRMM is included**, though #444 names only DTM and 129044: it says the same thing, and SPEC-0125
   left acting on it to #444. Cost if wrong: one match arm.
5. **One caution per message source**, as for source cautions. A receiver that sends both DTM and PGRMM
   can give two. Alternative: one per connection, which would let one receiver's WGS84 end another's
   caution. Cost if wrong: the alert's identity changes.
6. **Unknown after 5 minutes.** No source here states how often the three messages are sent; 5 minutes is
   far above the seconds between position messages. An unknown alert is not removed. Cost if wrong: one
   constant.
7. **64 senders**, the number SPEC-0113 keeps for transponders. A boat has a few GNSS receivers. Cost if
   wrong: one constant.
