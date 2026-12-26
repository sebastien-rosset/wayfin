# SPEC-0142: A statement's origin and observation

- **Charter job:** Navigate
- **Issue:** #509
- **Decision records:** ADR-0035, ADR-0003
- **Builds on:** SPEC-0138, SPEC-0139

## User story

As the crew, I want a value on the live display to be one that an instrument or the engine gave, and the parts
of one fix to be known as one, so that nothing made up passes for a measurement and no fix is mixed.

## Scope

- The engine says for each statement its **origin**: input, engine, plugin, AI or replay. A codec does not.
- Statements that came from one message, or that the engine worked out together, have one **observation**
  number. Each new group has a higher number.
- The store keeps both with each sample, and a reading returns them.
- The live value takes statements of origin input or engine only. Any other is counted and not kept, and
  does not change what is there, "no valid data" included.

## Acceptance criteria

1. A reading of a sample returns its origin and observation; statements handed in together share a number.
2. A plugin, AI or replay statement is not kept, is counted, and changes no earlier value.
3. What the engine's inputs apply has origin input, and derived true wind has origin engine.

## Out of scope

- A writer that is not an input or the engine (plugins, AI, replay). This is the gate they will meet.
- A store that shows a replay (ADR-0035): it is built with the replay writer.
- History and predictions (#505).

## Tests

| Criterion | Test | Data |
| --- | --- | --- |
| 1, 2 | `navcore` `store/tests.rs` | built statements |
| 3 | `engine` `tests/api.rs`, `navcore` `wind/tests.rs` | a log with one sentence of two values; a sailing boat |
