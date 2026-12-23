# SPEC-0029: NMEA 0183: count the sentences longer than the standard

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0014

## User story

As someone diagnosing a boat's network, I want each connection to tell me how many sentences it received that
were longer than the NMEA 0183 standard allows, so that a sender that breaks the standard is visible and not
silently accepted.

## Coverage goal

For #137. SPEC-0002 accepts sentences up to 256 characters, because real senders
exceed the standard's 80 (#119); this spec makes those sentences countable.

## Acceptance criteria

1. `FramerStats::over_standard` counts the lines handed over whose sentence is longer than
   `STANDARD_SENTENCE_LEN` (80) bytes. The sentence runs from its `$` or `!` to the end of the line, checksum
   included, and does not include a tag block before it.
2. A sentence of exactly 80 bytes is not counted; one of 81 is. A sentence of 256 (the longest accepted) is counted.
3. A tag block does not count towards the length: 80 bytes of sentence behind a 40-byte tag block is not counted.
4. A line that holds only a tag block, with no sentence, is not counted.
5. A sentence cut short by the start of the next one is counted by its own length, and so is one handed over by
   `finish`.
6. A line dropped as too long (`overflowed`) is not counted: it is counted there.
7. The count does not depend on how the bytes are chunked: byte by byte gives the same as one chunk.
8. Counting does not change what is handed over: every line is delivered as before.
9. `transport::Stats::framer.over_standard` is the sum over every connection the thread has had, like the other
   counters (the same path serves serial ports, TCP and UDP).
10. Text framing (SPEC-0025) never counts: it has no sentences.
11. The engine binary says once on the error output, for each connection, that its sender writes
    sentences longer than the standard, naming the connection.

## Decisions

1. **Count in the framer, not in the parser.** The framer sees every line once and already has the counters the
   connection reports. Alternative: a flag on each parsed sentence. Trade-off: that flag needs a place to go,
   which is the store model (#121); the counter needs none and answers the question "does this sender break the
   standard" now. Recommendation: framer. Cost if wrong: the parser gets a flag later; the counter stays.
2. **The limit is 80, the number SPEC-0002 gives for the standard** (82 with the line end). It is a constant
   (`STANDARD_SENTENCE_LEN`) next to `MAX_SENTENCE_LEN`, so a reader sees both numbers together. Merging accepts
   it; the standard itself was not read (ADR-0026), and SPEC-0002 states the number.
3. **`$` and `!` sentences use the same limit.** AIS sentences follow the same 82-character rule. Alternative:
   a separate one for `!`. Recommendation: one; no source gives another.
4. **The values of a long sentence carry no quality mark.** The checksum already covers its content, and
   being long says nothing about whether a value is right, so a mark would cast doubt on good data.
   The sender is what a user diagnoses, and the message names it. Cost if wrong: a flag on the store's
   entries.

## Tests

`stream/frame/tests.rs` (criteria 1 to 8 and 10) and `transport` `connection/tests.rs` and `tcp/tests.rs` (criterion 9) and `engine/tests/binary.rs` (criterion 11).

## Out of scope

Nothing.

## Sources

SPEC-0002 for the number 80. No standard was read.
