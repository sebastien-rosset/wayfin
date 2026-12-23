# SPEC-0053: Codes in the store: fix quality and integrity

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0027

## User story

As a skipper, I want to see how good my position fix is and whether the receiver warns about it, so that I
know when not to trust the position.

## Coverage goal

The store holds numbers and positions only (SPEC-0006), so the fields of SPEC-0031's sentences that are words
from a fixed list have no row (#172). This spec lets the store hold such a word and fills the two paths that
Signal K defines for them: the method of the fix and its integrity. Signal K has no path for the fix mode of a
GSA (2D or 3D); see Decision 3.

## Scope

| Part | Gives |
| --- | --- |
| `navcore::store::Value::Code(&'static str)` | a word from a fixed list, stored, selected and aged like any value |
| `ingest::mapping` | rows for `navigation.gnss.methodQuality` and `navigation.gnss.integrity` |
| `engine` binary | prints a code as it is, with no unit |

No dependency is added. The words are those of the Signal K schema (see Sources).

## The rows

| Sentence | Field | Path | Timeout | Rank |
| --- | --- | --- | --- | --- |
| GGA | fix quality | `navigation.gnss.methodQuality` | 5 s | 1 |
| GNS | modes | `navigation.gnss.methodQuality` | 5 s | 2 |
| RMC | mode | `navigation.gnss.methodQuality` | 5 s | 3 |
| GLL | mode | `navigation.gnss.methodQuality` | 5 s | 4 |
| GNS | navigational status | `navigation.gnss.integrity` | 5 s | 1 |
| RMC | navigational status | `navigation.gnss.integrity` | 5 s | 2 |

| Word of `methodQuality` | GGA quality | Mode letter |
| --- | --- | --- |
| `no GPS` | 0 | `N` |
| `GNSS Fix` | 1 | `A` |
| `DGNSS fix` | 2 | `D` |
| `Precise GNSS` | 3 | `P` |
| `RTK fixed integer` | 4 | `R` |
| `RTK float` | 5 | `F` |
| `Estimated (DR) mode` | 6 | `E` |
| `Manual input` | 7 | `M` |
| `Simulator mode` | 8 | `S` |

| Navigational status | Word of `integrity` |
| --- | --- |
| `S` | `Safe` |
| `C` | `Caution` |
| `U` | `Unsafe` |
| `V` | `no Integrity checking` |

## Rules

- **A code says what the receiver says about the fix.** It is a value also when the position of the same
  sentence is not live: a GGA with quality 0 gives `no GPS`, and one with quality 8 gives `Simulator mode`,
  while its position gives "no valid data" (SPEC-0031, unchanged).
- **A GNS has one mode for each satellite system.** Its word is `Simulator mode` if any mode is `S`, otherwise
  `Manual input` if any is `M`, otherwise `Estimated (DR) mode` if any is `E`, otherwise the best live mode in
  the order `R`, `F`, `P`, `D`, `A`. A live mode beside an unknown one gives its word, while the position
  stays "no valid data" (SPEC-0031). A GNS with no live system is void.
- **Unknown.** Another GGA quality or mode letter gives "no valid data". An absent quality, mode or status
  gives no entry.
- **Void.** A void sentence gives "no valid data" on these rows, like on every row (SPEC-0031). A decoder
  voids an RMC with mode `E`, `M`, `S` or `N`, a GLL with `N` and a GNS with no live system, so those do not
  name their mode; a GGA does (#174).

## Acceptance criteria

1. **Given** a report of `Value::Code("GNSS Fix")`, **then** the store's snapshot has it with its source,
   time and quality, and selection, staleness and failover are those of a number.
2. **Given** a GGA with each quality of the table, **then** `methodQuality` has its word; the position is
   live or not as before.
3. **Given** a GNS, RMC or GLL with each mode letter that its decoder keeps, **then** `methodQuality` has
   its word, and a GNS with mixed modes follows the rule above.
4. **Given** an RMC or GNS with each navigational status, **then** `integrity` has its word; without the
   field, there is no entry.
5. **Given** an unknown quality or mode letter, or a void sentence, **then** the rows give "no valid data"; an
   absent field gives no entry.
6. **Given** a status of `Unsafe` or `Caution` on a valid sentence, **then** the position is still given
   (Decision 1).
7. **Given** any row that gives a code, **then** the word is in the Signal K list of its path.
8. **Given** the binary with a log that has a GGA, **then** it prints `navigation.gnss.methodQuality` with its
   word, source and age.

## Changes to merged specs

The implementation pull request edits these with the code:

- SPEC-0006: `Value` has a third variant, `Code`.
- SPEC-0031, criterion 13: the other rows of a GGA are the same for every quality, except `methodQuality`.

## Budgets

The store budgets of `goals/budgets.toml` apply unchanged. `Value` stays `Copy`; a GGA, RMC, GNS or GLL adds
at most two entries.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **A receiver's `Unsafe` or `Caution` does not remove the position.** The word is stored beside it, and a
   warning to the crew is the alert manager's job (#127). Alternative: `Unsafe` makes the position "no valid
   data", so another source takes over. Trade-off: the alternative avoids using a position its own receiver
   warns about, but with one receiver it leaves the boat with no position at all. Recommendation: keep the
   position. Cost if wrong: until #127 the warning is only a word in the store, which nobody may look at.
2. **A code is a fixed word of the program (`&'static str`), not free text.** Alternative: owned text
   (`Arc<str>`), which would also hold names sent by a device, such as a destination. Trade-off: fixed words
   keep `Value` `Copy` and cannot carry anything a device invents; names need another variant later.
   Recommendation: fixed words. Cost if wrong: a variant is added, and code that copies values clones them.
3. **The GSA fix mode (2D or 3D) is not stored.** Signal K has no path for it. Alternative: a path of our own,
   which no other Signal K program would read. The fix mode already decides whether the dilution is used
   (SPEC-0031). Recommendation: leave it out, listed in #173. Cost if wrong: one row and one path.
4. **GGA quality 3 is `Precise GNSS`, and its position stays unused.** SPEC-0031 (Decision 8) does not count 3
   as live, and this spec does not change that. Cost if wrong: one number in SPEC-0031.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `navcore::store::tests`: `a_code_has_its_source_time_and_quality_in_the_snapshot`, `a_code_goes_stale_like_a_number`, `a_code_fails_over_and_back_like_a_number` | unit |
| 2 | `ingest::mapping::tests`: `a_gga_quality_gives_its_method_word`, `a_gga_quality_that_is_not_live_gives_no_valid_position`, `a_simulated_fix_is_named_in_the_store_and_its_position_is_not_given` | table-driven, unit |
| 3 | `ingest::mapping::tests`: `a_mode_letter_that_its_decoder_keeps_gives_its_method_word`, `a_gns_with_mixed_modes_gives_one_method_word`, `a_gns_with_several_modes` | table-driven |
| 4 | `ingest::mapping::tests`: `a_navigational_status_gives_its_integrity_word`, `a_sentence_without_the_mode_or_status_field_gives_no_entry_for_it` | table-driven |
| 5 | `ingest::mapping::tests`: `an_unknown_quality_or_mode_and_a_void_sentence_give_no_valid_codes`, `an_absent_field_gives_no_entry`, `a_void_sentence_gives_no_valid_data_on_every_row` | table-driven |
| 6 | `ingest::mapping::tests::an_unsafe_or_caution_status_does_not_remove_the_position` | table-driven |
| 7 | `ingest::mapping::tests`: `every_code_is_in_the_signal_k_list_of_its_path`, `the_code_rows_give_all_the_words_of_their_lists_and_no_other` | property, table-driven |
| 8 | `crates/engine/tests/binary.rs::the_method_of_a_fix_is_printed_as_its_word_with_source_and_age_and_no_unit`, `engine::report::tests::a_code_is_printed_as_it_is_with_no_unit` | integration, unit |

## Out of scope

- A code from another receiver than the selected position: SPEC-0063.
- The GSA fix mode and the other fields with no Signal K path: SPEC-0068, #255.
- Estimated, manual and simulated positions as values of their own: #174.
- Warnings from these words: #127.
- The same paths from NMEA 2000: #205.

## Sources

Signal K specification, `schemas/groups/navigation.json` (`gnss.methodQuality` and `gnss.integrity`),
<https://github.com/SignalK/specification>.
