# SPEC-0141: Refused values are said

- **Charter job:** Navigate
- **Issue:** #510
- **Decision records:** ADR-0035
- **Builds on:** SPEC-0138, SPEC-0007 (the engine API)

## User story

As the crew, when a device's values are not used because they cannot be true, I want to see which value of
which device that is, so that a broken or misconfigured sensor does not just look silent.

## Scope

The store keeps, for each path and source, how many reports its path's contract refused. The engine gives
them with the connection that the source belongs to.

- At most 256 pairs of path and source are listed. A further pair is counted in the total only.
- The pairs of a connection that is withdrawn (removed, or changed) go with it.
- A count never goes down while its connection stands: it says what happened, not what is wrong now.
- A connection lists its pairs in order of path, then source.

## Acceptance criteria

1. A refused report is listed with its path, its source and a count; an accepted one is not.
2. No more than 256 pairs are listed, the total still counts every refused report, and withdrawing the
   sources removes their pairs.
3. `Connection::refused` lists the pairs of that connection's sources.

## Out of scope

- A page or a status line that shows them (no screen is designed yet).
- An alert for a source whose values are refused.
- Reports refused before the store, by a decoder or a rule of SPEC-0140 (#527).

## Tests

| Criterion | Test | Data |
| --- | --- | --- |
| 1, 2 | `navcore` `store/tests.rs` | built values |
| 3 | `engine` `tests/api.rs` | a log with a roll of more than a full turn |
