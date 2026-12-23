# SPEC-0014: NMEA 0183 tag blocks and multi-sentence assembly

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0023, ADR-0026

## User story

As the engine reading a boat's NMEA 0183 networks, I want the metadata a multiplexer adds in front of a
sentence (which port it came from, when it arrived) and the messages that span several sentences (the
satellites in view, an AIS message, a text, a route) as one whole message each, so that no input is
lost or misread because of how it was framed, and so that a half-received message is never shown as
a complete one.

## Coverage goal

Tracking issue #72, and the groundwork for #73 (AIS), the GSV, TXT and RTE sentences of #80 and the
recorded-log replay of #71. Two independent, pure pieces, both in `ingest`:

1. **Tag blocks** (`\...*hh\` in front of a sentence): split off and decoded.
2. **Assembly of multi-sentence messages** (fragment `n` of `m`): a bounded, timed collector that
   hands back the parts of a message in order once it is complete, and that says what it dropped and
   why.

Sentences of a tag block group and the NMEA 4.00 keys were added later (criteria 26 to 28). The
I/O that feeds these modules is not part of it (Out of scope).

## Scope

Two new modules, `nmea0183::tag` and `nmea0183::assemble`. Neither changes `validate` or `parse`:
SPEC-0002 and SPEC-0005 apply unchanged to the sentence that follows a tag block, and a line that starts
with a backslash is still `MissingStart` for `validate`. The caller splits the tag block off first.

Neither reads a clock, a file or a socket: time is an argument (Decision 1), so a replay at any speed
(#69) drives them exactly as live input does.

## Acceptance criteria

Tag blocks (`tag::split`):

1. **Given** a line that does not start with a backslash, **then** `tag` is `None` and `sentence` is
   the whole line, unchanged, whatever the line holds.
2. **Given** the public example `\g:1-2-73874,n:157036,s:r003669945,c:1241544035*4A\!AIVDM,1,1,,B,15N4cJ`005Jrek0H@9n`DW5608EP,0*13`,
   **then** the group is 1 of 2 with id 73874, the line count is 157036, the source is `r003669945`, the
   time is 1241544035 seconds, and `sentence` is the text after the closing backslash, byte for byte.
3. **Given** the second public example `\s:Satelite_1,c:1553390539*62\!AIVDM,1,1,,A,13M@ah0025QdPDTCOl`K6`nV00Sv,0*52`,
   **then** the source is `Satelite_1` and the time is 1553390539 seconds.
4. **Given** a tag block, **then** its checksum is the XOR of the characters between the two
   backslashes, before the `*` (the rule SPEC-0002 uses for a sentence), as two hexadecimal digits of
   either case. A mismatch is `ChecksumMismatch { computed, transmitted }`, a missing `*` is
   `MissingChecksum`, anything but two hexadecimal digits after it is `InvalidChecksumDigits`. The
   checksum is checked before any field, so a corrupted block reports only that. In each of these
   cases the sentence after the block is still returned (Decision 2).
5. **Given** a line that starts with a backslash, **then** a closing backslash must follow: without
   one the result is `Err(Unterminated)`; a block of more than `MAX_TAG_BLOCK_LEN` (160) characters
   between the backslashes is `Err(TooLong(length))`; exactly 160 is accepted. These two are the only
   errors of `split` itself, because without the closing backslash the sentence cannot be found.
6. **Given** the `c` key, **then** it holds decimal digits only, at most 15 of them. A value below
   100 000 000 000 is seconds since the Unix epoch and any other is milliseconds (`TagTime::Seconds`
   and `TagTime::Milliseconds`, Decision 5). A sign, a fraction, a letter or more than 15 digits is
   `InvalidValue('c')`.
7. **Given** the `d` (destination) or `t` (text) key, **then** the value is at most 15 characters
   (exactly 15 is accepted) of printable ASCII other than `*`; a longer value or any other character
   is `InvalidValue` with the key.
8. **Given** the `n` (line count) or `r` (relative time) key, **then** the value is a positive decimal
   integer (`n` up to `u32::MAX`, `r` up to `u64::MAX`); zero, a sign, a fraction, a letter or an
   overflow is `InvalidValue` with the key.
9. **Given** the `g` (sentence group) key, **then** the value is three unsigned decimal integers
   separated by `-`: the sentence number, the number of sentences in the group and the group id, with
   the number at least 1 and not above the total; otherwise `InvalidValue('g')`.
10. **Given** the `s` (source) key, **then** the value is printable ASCII other than `*`, of any length
    the block can hold; any other character is `InvalidValue('s')`.
11. **Given** a key with an empty value, **then** it is absent (`None`), not zero and not an empty
    string. An empty block (`\*00\`) is valid and has every field absent. An empty entry in the list
    (`c:1,,s:x`, or a trailing comma) is `EmptyField`.
12. **Given** the entries of a block, **then** an entry without a colon is `MissingColon`; a key that is
    not exactly one ASCII letter is `InvalidKey`; a key that occurs twice is `DuplicateKey` with the key;
    any other single letter than those of criteria 6 to 10 and 26 is not an error and is listed, in order, in
    `unknown_keys` (Decision 8).
13. **Given** a block with a non-ASCII character, **then** `tag` is `Some(Err(NonAscii))` and the
    sentence after it is still returned.
14. **Given** a sentence preceded by a tag block, **then** `parse` of the returned `sentence` equals
    `parse` of the same sentence without the block, whether the block is valid or not.
15. **Given** any string, **then** `split` never panics, and its `sentence` is always a suffix of the
    input (`crates/ingest/fuzz`, ADR-0023).

Multi-sentence assembly (`assemble::Assembler`):

16. **Given** a fragment 1 of 1, **then** the result is `Complete` with that one part at once, and nothing
    is kept.
17. **Given** fragments 1 to `m` of one key in order, **then** the first `m - 1` return `Pending` and the
    last returns `Complete` with the `m` parts in order; the group is then gone, and a second group
    with the same key assembles the same way.
18. **Given** groups whose keys differ in talker, sentence type or sequence id, **then** they assemble
    independently, even when their fragments are interleaved.
19. **Given** a total of 0 or above the assembler's limit (`MAX_FRAGMENTS`, 9; 99 for TXT), or a number of 0 or above the total, **then**
    the result is `Rejected(InvalidFragment)` and no state changes.
20. **Given** a fragment `n > 1` with no pending group, **then** `Rejected(Orphan)`; **given** a pending
    group, a fragment whose number is not the next one expected (a repeat or a skip) is
    `Rejected(OutOfOrder)`, and one whose total differs from the group's is `Rejected(TotalChanged)`;
    in both of those cases the pending group is discarded, because what it holds can no longer be
    completed truthfully.
21. **Given** a pending group and a fragment 1 of the same key, **then** the pending group is discarded
    and a new one starts (the usual end of a lost last fragment).
22. **Given** a group whose last fragment arrived more than the timeout ago (3 s by default; exactly
    the timeout is still alive), **then** it is discarded, on the next `push` or on `expire(now)`,
    and a later fragment of it is an orphan. A fragment refreshes the group's age. A `now` earlier
    than a previous one is treated as no time having passed; it never panics and never expires
    anything.
23. **Given** more pending groups than `max_groups` (16 by default; 0 is treated as 1), **then** when a
    new group starts the one whose last fragment is oldest is discarded (the earliest started of
    equals), so memory stays bounded.
24. **Given** any sequence of operations, **then** the counters (`completed`, `expired`, `replaced`,
    `evicted`, `broken`, `rejected`) add up: every group started ends as exactly one of completed,
    expired, replaced, evicted or broken, or is still pending.
25. **Given** any random sequence of pushes and expiries, **then** the number of pending groups never
    exceeds `max_groups`, a `Complete` has exactly `total` parts, in order, and nothing panics
    (property test, and the fuzz target).

NMEA 4.00 keys and groups:

26. **Given** the keys of the 4.00 form (IEC 62320-1), **then** `x` is read as `n` (line count), `i` as
    `t` (text), and a key `<number>G<total>` with the group id as its value as `g`, each with the value
    rules of criteria 7 to 9. Two spellings of one entry in a block are `DuplicateKey` with the 4.10
    letter.
27. **Given** lines of one group, **then** `message::TagGroupAssembler` returns their sentences in
    order once all have arrived, whatever their types. A group is named by id and the source of its
    first line; a later line without a source joins the one waiting group of its id, and is
    `Rejected(Orphan)` when two sources wait on it. A group holds at most 99 lines and follows criteria
    19 to 24. A line with no valid group, or with a sentence over 256 characters, is
    `Rejected(InvalidFragment)`.
28. **Given** `n`, `r`, `d` and `t`, **then** they are decoded and exposed on `TagBlock` and nothing
    acts on them (Decision 10).

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Time is an argument; one assembler per input.** `push(now, ...)` takes a `Duration` since any
   fixed start the caller chooses (a monotonic clock live, the recorded time in a replay). Alternative:
   the assembler reads a `Clock` (as the store does). Trade-off: a clock inside makes a replay at 10x
   speed time out groups at the wrong rate, which is the case the maintainer named for #69; passing
   time costs one argument per call and a caller that holds the clock. A separate `Assembler` per input
   (one per serial port or socket) keeps the keys of two senders from colliding (two receivers that
   both use sequence id 3) at no cost in code. Recommendation: as written. Cost if wrong: a thin
   wrapper that supplies the time.
2. **A bad tag block does not discard the sentence.** `split` returns the sentence even when the block
   fails its checksum or a value check, and says what failed in `tag`. Alternative: any block error
   drops the line. Trade-off: the sentence has its own checksum (SPEC-0002), so it is as trustworthy
   as it was; dropping it for a metadata error would lose a position or a depth because a multiplexer
   wrote a bad time. The cost of keeping it is that the caller sees a `Some(Err(..))` it may ignore, and
   a sentence whose tag said it was part of a group (`g`) may be assembled without the tag's help,
   which is what the sentence's own fragment fields do anyway. Recommendation: as written. Cost if
   wrong: one `match` at the call site, and a test.
3. **Fragments must arrive in order, one group per key.** Alternative: accept any order and sort by
   number. Trade-off: in-order needs no per-fragment slots and no "which ones are missing" state, and
   what a serial line or a TCP stream delivers is in order; UDP can reorder, and an AIS message whose
   fragments arrive swapped is dropped (counted as `broken`) rather than assembled. Accepting any order
   would need up to 9 slots per group and a rule for duplicates. Recommendation: in order; if UDP
   transport shows swapped fragments in practice (#71), revisit with a measured rate. Cost if wrong: a
   slot vector in `Group`, and the tests for duplicates.
4. **The key is talker, sentence type and sequence id; not the radio channel.** AIS fragments carry a
   sequence id that ties them together; GSV and a sentence without one are keyed by talker and type
   (the `None` sequence). Alternative: include the channel (A or B). Trade-off: the source I found says
   the sequence id ties the fragments and does not say whether fragments of one message may use
   different channels, so including the channel could split a real message while leaving it out could
   join two messages that share an id on two channels; the second needs two senders with the same id
   in the same second, and the order rule (Decision 3) breaks the join instead of producing a wrong
   message. Recommendation: as written. Cost if wrong: one field in the key.
5. **`c` is seconds below 10^11 and milliseconds from there.** The one public source I read says it
   does not know the unit; its example is in seconds and a different source's example reads it as
   seconds. Alternative: a configured unit, or only seconds. Trade-off: 10^11 seconds is the year
   5138 and 10^11 milliseconds is 1973, so no real time in either unit is misread, and no
   configuration is needed; a sender that uses another unit (microseconds, 16 digits) is `InvalidValue`
   and visible. Tag time is data only, never used for freshness (the SPEC-0005 rule for UTC times), so
   a misclassified value cannot make an old value look live. Recommendation: as written. Cost if
   wrong: a configuration value.
6. **The numbers.** `MAX_TAG_BLOCK_LEN` = 160: a block with every key at its largest (`c` with 13
   digits, `d` and `t` of 15 characters, a `g` of three 7-digit numbers, `n` and `r` of 10 and 14
   digits, a source of 20 characters, six commas and the checksum) is 133 characters, so 160 holds
   it with room and stays a bound a line reader can buffer. `MAX_FRAGMENTS` = 9: the public GSV layout
   numbers sentences 1 to 9, and the longest AIS message the public tables list (type 6) takes five. A
   TXT has a limit of 99 of its own (#146, SPEC-0018); its groups are dropped by the same timeout and `max_groups`, so the text held at once stays under 400 KB per input (16 groups of 98 parts of at most 256 bytes). `max_groups`
   = 16: a boat has about four GSV groups (one per constellation talker), up to ten AIS sequence ids
   (0 to 9) in flight and a TXT or two. Timeout 3 s: at 4800 baud, 8N1, an 82-character sentence takes
   about 170 ms, a nine-fragment GSV burst about 1.5 s, and 3 s is twice that. Worst-case memory is
   16 groups of 9 parts of at most one sentence (256 bytes) each: about 37 KB plus the part type's own
   overhead. As the code grows: more constellations or senders raise `max_groups` (the field is
   public in `Limits`), a faster link lowers the timeout; both are arguments, not constants.
7. **`g` groups are assembled on request, by `TagGroupAssembler`.** Alternative: make the fragment
   assemblers use the group. Trade-off: fragments already number themselves, so a consumer of AIS
   or GSV needs no group; a group of unlike sentences (a report and a line about its signal) has no
   consumer in the engine, and the sentences that would go with a report are not decoded.
   Recommendation: keep it a separate piece that a caller opts into. No capture of a group of unlike
   sentences backs it; the recorded groups we have are AIS fragments. Cost if wrong: unused code.
8. **Unknown keys are kept as names, not errors.** A letter that neither form defines is listed in
   `unknown_keys`. Alternative: reject. Trade-off: rejecting loses the rest of the block for one key.
   Recommendation: keep. Cost if wrong: one check.
9. **No test of another module changes.** The 4.00 keys change one SPEC-0014 test that used `x` and
   `i` as examples of unknown letters.
10. **Nothing acts on `n`, `r`, `d`, `t`.** `n` counts lines, which only a link diagnostic would use and
    there is none yet. The unit of `r` is not established. `d` and `t` address and label lines for a
    receiver that filters, and the app has no such setting. Alternative: invent a use. Trade-off: a
    guessed use could drop or mislabel input. Cost if wrong: the values are already on `TagBlock`.
11. **What the 4.00 keys rest on.** The grouping key `<number>G<total>:<id>` is in gpsd's table and in
    the sample lines and tests of AisLib (criterion 27's recorded test). `x` and `i` are in gpsd's
    table only. Alternative: leave them as unknown keys until a second source. Trade-off: the
    maintainer ruled that common open-source practice is enough evidence (#177). Cost if wrong: a
    line count or a text read from a key that meant something else; nothing acts on either.
12. **The numbers of a group.** 99 lines, the TXT limit, so that nothing that can number itself is
    refused. A sentence over 256 characters (SPEC-0029) is not kept, so 16 groups of 98 lines are
    at most about 400 KB per input.

## Design

No UI. Two pure modules in `crates/ingest/src/nmea0183/`: `tag.rs` (`split`, `TagBlock`, `TagTime`,
`TagGroup`, `TagError`, `Split`, `MAX_TAG_BLOCK_LEN`) and `assemble.rs` (`Assembler<T>`, `GroupKey`,
`Limits`, `Outcome`, `Reject`, `Counters`, `MAX_FRAGMENTS`). `Assembler` is generic over the part type
so that GSV can assemble satellites, AIS and TXT can assemble text, and RTE can assemble waypoint lists
without a conversion; a part comes from one sentence of at most 256 characters, so the memory bound
needs no byte accounting. The fuzz package gains a target, `tag_and_assemble`.

How the pieces are used (the transports of #71 will do this): read a line; `tag::split`; `parse` the
sentence; if the decoder says it is a fragment, `push` it with the time and a key built from its talker,
type and sequence id; on `Complete`, build the whole message from the parts.

## Budgets

No budget in `goals/budgets.toml` applies. The mutation score of `ingest` (ADR-0025, at least 0.85)
and the line-coverage floor apply, as for every group.

## Tests

In `crates/ingest/src/nmea0183/tag/tests.rs`, `crates/ingest/src/nmea0183/assemble/tests.rs` and
`crates/ingest/tests/tag_blocks.rs`. The names are the plan.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `tag::tests::no_tag_block_leaves_the_line_alone` | unit |
| 2 | `tag::tests::public_example_with_group_and_source` | unit |
| 3 | `tag::tests::public_example_with_source_and_time` | unit |
| 4 | `tag::tests::checksum_rules` | unit |
| 5 | `tag::tests::structure_and_length_limit` | unit |
| 6 | `tag::tests::time_units_and_limits` | unit |
| 7 | `tag::tests::destination_and_text_limits` | unit |
| 8 | `tag::tests::line_count_and_relative_time` | unit |
| 9 | `tag::tests::group_grammar` | unit |
| 10 | `tag::tests::source_characters` | unit |
| 11 | `tag::tests::empty_values_and_empty_block` | unit |
| 12 | `tag::tests::key_rules_and_unknown_keys` | unit |
| 13 | `tag::tests::non_ascii_block_keeps_the_sentence` | unit |
| 14 | `tests/tag_blocks.rs::tagged_sentence_parses_like_the_plain_one` | integration |
| 26 | `tag::tests::keys_of_nmea_4_00` | unit |
| 27 | `tests/tag_blocks.rs::a_group_of_unlike_sentences_is_collected_in_order` | integration |
| 27 | `tests/tag_blocks.rs::a_recorded_group_names_its_time_on_the_first_line_only`, `group_lines_without_a_source_and_the_limits_of_a_group`, `a_sentence_too_long_for_the_standard_is_not_kept` | integration |
| 28 | `tag::tests::line_count_and_relative_time`, `destination_and_text_limits` | unit |
| 15 | `tag::tests::split_never_panics`, `crates/ingest/fuzz` | property / fuzz |
| 16 | `assemble::tests::single_fragment_completes_at_once` | unit |
| 17 | `assemble::tests::in_order_group_completes` | unit |
| 18 | `assemble::tests::keys_are_independent` | unit |
| 19 | `assemble::tests::invalid_fragment_numbers` | unit |
| 20 | `assemble::tests::orphan_out_of_order_and_changed_total` | unit |
| 21 | `assemble::tests::a_new_first_fragment_replaces_the_group` | unit |
| 22 | `assemble::tests::timeout_boundary_refresh_and_clock_going_back` | unit |
| 23 | `assemble::tests::bounded_groups_evict_the_oldest` | unit |
| 24 | `assemble::tests::counters_account_for_every_group` | unit |
| 25 | `assemble::tests::random_pushes_keep_the_invariants`, `crates/ingest/fuzz` | property / fuzz |

## Out of scope

Each item links to a deferred issue; none is dropped.

- Reading a stream into lines (resynchronising after garbage, serial, TCP, UDP): #71.
- Which sentences use the assembler: GSV, TXT and RTE (this PR, own specs), AIS (#73).

## Sources

Public references only (ADR-0026); the standards were not consulted. Excerpts from fetched pages.

- gpsd's AIVDM reference (gpsd.gitlab.io/gpsd/AIVDM.html), "NMEA Tag Blocks": the backslash
  delimiters, the comma-separated `key:value` entries, the `*` and checksum before the closing
  backslash, the seven keys (`c`, `d`, `g`, `n`, `r`, `s`, `t`) with `d` and `t` at most 15
  characters, the `g` form of three dash-separated integers (sentence number, total, group id), the
  note that the unit of `c` and `r` is not established, the NMEA 4.00 note, and the first example
  (criterion 2). The page does not say how the checksum is computed.
- The documentation of a Go parser (pkg.go.dev, adrianmo/go-nmea): the backslash as the tag block
  separator, `s` as the source, `c` read as Unix seconds, and the second example (criterion 3). It
  does not explain the checksum either.
- **The checksum rule** (XOR of the characters between the backslashes and the `*`) is not stated by
  either source. I computed it for both examples and for the AIVDM sentences that follow them: all
  three match the transmitted digits (`4A`, `62` and `13`). That is the whole evidence for it.
- gpsd's AIVDM reference, "AIVDM/AIVDO Sentence Layer": fragment count (field 2), fragment number
  (field 3, one-based), sequential message ID (field 4, empty for single-sentence messages and tying
  the fragments of a longer one together), radio channel (field 5), and the 82-character limit that
  makes messages span several sentences. The page does not describe reassembly; the in-order rule and
  the key are mine (Decisions 3 and 4). Type 6 spanning up to five sentences is from the same page.
- gpsd's NMEA reference (gpsd.gitlab.io/gpsd/NMEA.html), GSV: the total number of sentences in the
  group (field 1, 1 to 9) and the number of this one (field 2).
- **Resting on one source:** every tag block key and its limits (gpsd alone, with one second source
  for the example and for `s` and `c`); the fragment fields of AIVDM (gpsd alone); the claim that a
  tag block is limited to 160 characters is mine (Decision 6), no source gives a limit.
- **Not read:** the tag block section of IEC 61162-1 and NMEA 0183 4.10 (paid standards), so the
  semantics of `r` (its unit), `n` (line count of what, exactly) and of a group without `g` are
  recorded as the sources give them and no further.
