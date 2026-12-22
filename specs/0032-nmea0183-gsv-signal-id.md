# SPEC-0032: GSV signal id to a named signal

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0026

## User story

As a skipper checking my GNSS receiver, I want a GSV group to say which signal of which constellation
its satellites were tracked on (GPS L1 C/A, Galileo E5b, BeiDou B1I...), so that two groups of one
constellation on different frequencies are not mixed up, and a receiver that tracks only one band can
be told from one that tracks several.

## Coverage goal

SPEC-0016 decodes the signal id of a GSV (NMEA 4.10 and later) and keeps it as the text the sender
wrote. This spec adds what it means, which depends on the constellation: the same number is another signal
on another system. It covers the six systems of the public tables: GPS (and SBAS), GLONASS, Galileo, BeiDou,
QZSS and NavIC. Closes #143.

## Scope

New module `ingest::nmea0183::signal` (pure; no I/O):

| Item | Gives |
| --- | --- |
| `Constellation` | `Gps`, `Glonass`, `Galileo`, `Beidou`, `Qzss`, `Navic`; `Constellation::from_talker(Talker)` |
| `Signal` | `constellation`, `id: u8`, `name: Option<&'static str>` |
| `signal(Talker, &str) -> Option<Signal>` | the signal a talker's id text means |
| `SIGNALS: &[Row]` | the table, as data: constellation, id, name, `confirmed` |
| `Gsv::signal()`, `SatellitesInView::signal()` | the signal of a sentence and of an assembled group |

No field is added to `Gsv` or `SatellitesInView`; `signal_id` stays the text as sent (Decision 1).

## The table

An id is one hexadecimal digit: `0` to `9`, `A` to `F`. `0` is "all signals" for every system.
"Confirmed" means at least two manufacturers' public manuals agree on the row (see Sources); the other rows
come from one manufacturer's table.

| System (talker) | Id: signal |
| --- | --- |
| GPS and SBAS (`GP`) | 1: L1 C/A\*, 2: L1 P(Y), 3: L1 M, 4: L2 P(Y), 5: L2C-M, 6: L2C-L\*, 7: L5-I, 8: L5-Q |
| GLONASS (`GL`) | 1: L1 C/A\*, 2: L1 P, 3: L2 C/A\*, 4: L2 P |
| Galileo (`GA`) | 1: E5a, 2: E5b\*, 3: E5a+b, 4: E6-A, 5: E6-BC, 6: L1-A, 7: L1-BC\* |
| BeiDou (`GB`, `BD`) | 1: B1I\*, 2: B1Q, 3: B1C, 4: B1A, 5: B2-a, 6: B2-b, 7: B2 a+b, 8: B3I, 9: B3Q, A: B3A, B: B2I\*, C: B2Q |
| QZSS (`GQ`) | 1: L1 C/A, 2: L1C (D), 3: L1C (P), 4: LIS, 5: L2C-M, 6: L2C-L, 7: L5-I, 8: L5-Q, 9: L6D, A: L6E |
| NavIC (`GI`) | 1: L5-SPS, 2: S-SPS, 3: L5-RS, 4: S-RS, 5: L1-SPS |

\* confirmed. Every id not in the table (the rest of `0`-`F`) is reserved.

## Acceptance criteria

1. **Given** the table, **then** no (system, id) occurs twice, every id is 0 to 12, every system has id 0
   named "all signals", and the confirmed rows are exactly the 8 marked above (GPS 1 and 6, GLONASS 1 and 3,
   Galileo 2 and 7, BeiDou 1 and B).
2. **Given** every row of the table and the talker of its system, **then** `signal` returns that system,
   that id and that name.
3. **Given** the talkers `GP`, `GL`, `GA`, `GB`, `BD`, `GQ` and `GI`, **then** they give the systems in the
   table; `GN`, `HE`, `II` and any other talker give none, and so does `signal` for them, whatever the id.
4. **Given** an id text that is not exactly one upper-case hexadecimal digit (empty, `a`, `10`, `G`, `-1`),
   **then** `signal` gives `None`.
5. **Given** a one-digit id that is in no row of the system (GPS `9`, Galileo `F`), **then** `signal` gives
   the system and the id with no name.
6. **Given** the same id on talkers of different systems (`1` on `GP`, `GL`, `GA`, `GB`, `GQ`, `GI`), **then**
   the names differ: L1 C/A, L1 C/A, E5a, B1I, L1 C/A, L5-SPS, and the systems differ.
7. **Given** a parsed GSV with a signal id (`GAGSV,1,1,01,03,03,111,00,7`), **then** `Gsv::signal()` is
   Galileo, 7, `L1-BC`, and `signal_id` is still `Some("7")`; without an id it is `None`; with an id of two
   characters (`A1`, accepted by SPEC-0016) it is `None`.
8. **Given** a group of two GSV sentences with the same id, assembled, **then** `SatellitesInView::signal()`
   is that signal; sentences that disagree are `Inconsistent` already (SPEC-0016) and give no group.
9. **Given** any talker and any text, **then** `signal` returns without panicking (property test).

## Budgets

None. The table is a `const` slice of 52 rows; a lookup is a linear scan of it.

## Decisions

1. **The signal is worked out from the id on demand, not stored.** Now: `Gsv::signal()` and
   `SatellitesInView::signal()` compute it; `signal_id` stays text. The issue asked for it "on
   `SatelliteInView`". Alternative: a field on each satellite or on the sentence. Trade-off: the id belongs to
   the sentence (NMEA 4.10 sends one for all its satellites), so a field on each satellite repeats it up to 4
   times; a field on `Gsv` and `SatellitesInView` breaks every place that builds one with a struct literal
   (tests, the assembler) and says the same thing twice. Recommendation: derive it. Cost if wrong: moving it to
   a field later is a small change; the method stays.
2. **A `GN` talker has no system, so its id is not interpreted.** A combined `GN` GSV would mix systems in
   one sentence, and the id of one number would have no single meaning. Alternative: guess the system from the
   satellite ids. Trade-off: the satellite numbering overlaps between systems in some receivers. A wrong name
   is worse than none; `signal_id` text remains. Cost if wrong: a receiver that sends `GNGSV` with ids shows
   no names until a capture shows how it numbers them.
3. **A reserved id keeps its system and number, with no name.** Alternative: `None`. Trade-off: with the
   number a consumer can still group satellites by (system, id) and tell two unknown signals apart; without it
   two different unknown signals look the same. Recommendation: keep it. Cost if wrong: none; a name can be
   added to the table by one row.
4. **Rows that only one manufacturer's manual lists are in the table, marked unconfirmed.** Alternative: only
   the 8 confirmed rows. Trade-off: the others come from a vendor's published table that covers all six systems
   and that a second public source (the .NET `NmeaParser` documentation) repeats, so it is likely right; keeping
   them out would leave most real signals (L5, E1, B2a...) unnamed. Recommendation: include them with the flag,
   so a test or a head can tell. Cost if wrong: a wrong name for a rarely used signal, found by a capture and
   fixed by one row.
5. **An id that is not one upper-case hexadecimal digit is not a signal.** The standard's tables number the
   signals in hexadecimal; a sender that writes `a` or two digits is outside it. Alternative: accept lower
   case. Trade-off: leniency costs nothing here, but it is one more thing to test and no sender is known to
   do it. Recommendation: strict. Cost if wrong: a receiver that sends lower case shows no name.

If the maintainer does not answer, merging accepts these entries as written.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `nmea0183::signal::tests::the_table_is_well_formed` | unit |
| 2 | `nmea0183::signal::tests::every_row_is_found_by_its_talker_and_id` | table-driven |
| 3 | `nmea0183::signal::tests::the_talker_gives_the_system` | unit |
| 4 | `nmea0183::signal::tests::an_id_that_is_not_one_hex_digit_is_no_signal` | unit |
| 5 | `nmea0183::signal::tests::a_reserved_id_has_no_name` | unit |
| 6 | `nmea0183::signal::tests::one_number_is_another_signal_on_another_system` | unit |
| 7 | `nmea0183::parse::tests::gsv_signal_is_named` | unit |
| 8 | `nmea0183::message::tests::an_assembled_group_has_its_signal` | unit |
| 9 | `nmea0183::signal::tests::signal_never_panics` | property |

## Out of scope

- Mixed-system `GN` GSV sentences (Decision 2): needs a capture of a receiver that sends them with ids.
- GSA's system id field and the signal id of GRS and GST: the decoders do not have them; tracked in #147's
  list of remaining sentences.
- Showing the signal in a head, and using it to count satellites by band: #121's mapping and a design frame.

## Sources

- NovAtel OEM7 documentation, `GPGRS` log page (`docs.novatel.com/OEM7/Content/Logs/GPGRS.htm`): the table of
  system and signal ids for the six systems. It does not name the NMEA version; the table is used for the GSV
  field of NMEA 4.10 and later, which numbers signals the same way (checked against the three manuals below).
- Telit LE910Cx software user guide, GSV table: GPS and SBAS 1 = L1 C/A, GLONASS 1 = L1 C/A, Galileo 7 =
  E1 B/C, BeiDou 1 = B1I.
- Xsens/Vectornav (`mtidocs.xsens.com`, GSV page): GPS L1 C/A 1 and L2C-L 6, Galileo L1-BC 7 and E5b 2, BeiDou
  B1I 1 and B2I B, GLONASS G1 C/A 1 and G2 C/A 3.
- Locosys GPS module datasheets: GLONASS L1 C/A 1.
- The `NmeaParser` .NET library documentation repeats the NovAtel table; it is not counted as a second source.
- Not consulted: the NMEA and IEC standards (ADR-0026). The names are the manufacturers' signal names
  restated; the layout of the table is ours.
