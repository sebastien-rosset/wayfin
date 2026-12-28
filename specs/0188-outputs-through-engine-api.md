# SPEC-0188: Reading and switching outputs through engine-api

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0003 (read and safety operations), ADR-0013 (outputs), ADR-0029 (documents)
- **Issue:** part of #150
- **Builds on:** SPEC-0077 (connection documents), SPEC-0104 (a trait for safety operations), SPEC-0147,
  SPEC-0157 and SPEC-0160 (what a connection sends)

## User story

As someone who builds on the engine, I want to read what the app is sending to the boat, see what has
stopped, and switch each output on and off, so that nobody has to edit a file on the boat's computer to
give the autopilot a course or take it away.

## Behaviour

**Read** (ADR-0003 group *read*). A client of `Engine` can read, for each connection document:

- what can be written to it: nothing, NMEA 0183 sentences, or NMEA 2000 messages through a gateway;
- what is switched on: the course sentences or messages (`course_output`), the reference of the bearings
  (`course_bearings`) and the kinds relayed (`relay`);
- the state of each thing switched on, as one of:

| State | Meaning |
| --- | --- |
| sending | on, something has been written, and neither waiting nor stopped |
| waiting | on, with nothing to send and no caution: no active course, a restored course not yet touched, a replayed log, or no report to relay yet |
| stopped | the caution of SPEC-0145 or SPEC-0160 applies; with the reason: stale input, a value that cannot be written, silence, a failed write |
| not open | the connection is disabled or cannot be opened |
| not chosen | the course goes to a preferred connection (SPEC-0147, criterion 5) |

**Switch** (ADR-0003 group *safety*). A second trait, `OutputControl`, sets the three fields of one
connection together. It is not on `Engine`. Who starts an engine gets it from the handle for a client that
it names, as for `Safety` (SPEC-0104). The engine writes the connection's document and applies it before the
call returns, so a read that follows shows the new choice. The names are those of the documents.

A call is refused, and nothing changes, when: there is no such connection; the connection cannot carry what
is asked (the rules of SPEC-0147, 0152, 0157 and 0160); the document on disk cannot be read; the file
cannot be written; or the engine has stopped. The refusal says which.

**Writing the document.** Only `course_output`, `course_bearings` and `relay` change. Every other key,
and the user's comments, stay. An empty list removes its key. The new file replaces the old one in one
step, so a crash leaves one or the other.

**Who did it.** Each change is a notice naming the connection and the client.

## Acceptance criteria

Not implemented: #150

1. **Given** a connection with no output fields, **then** a read says what it can carry and that nothing
   is on.
2. **Given** an `OutputControl` for a client named `a`, **when** it switches `apb` and `rmb` on for a
   serial connection with an active course, **then** the call succeeds, the sentences are written, a read
   says *sending*, and a notice names the connection and `a`.
3. **Given** the same, **when** it switches them off, **then** nothing more is written, no caution is
   raised and the document has no `course_output` key.
4. **Given** a switched-on output, **then** the engine started again on the same data directory reads and
   sends the same.
5. **Given** a document with comments and other fields, **when** an output is switched, **then** all of
   them are unchanged.
6. **Given** each refusal above, **then** the call names it, the file is byte for byte as before and
   sending goes on as before.
7. **Given** a write that is interrupted, **then** the document is the old one or the new one.
8. **Given** an output that stops, **then** a read says *stopped* with its reason, and *sending* again
   when it resumes.
9. **Given** each other state of the table, **then** a read says it.
10. **Given** an editor changes the document after a call, **then** the file's content applies, as in
    SPEC-0077.
11. **Given** a client that holds only `&dyn Engine`, **then** it cannot switch an output: the code does
    not compile.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **A narrow operation for the three output fields, not general document editing.** Alternative: wait for
   #275, which changes any setting or document. Trade-off: #275 is much larger, and switching an output is
   a safety operation (ADR-0003) that a general "change settings" grant should not include. #275 can reuse
   the writer. Recommendation: the narrow one. Cost if wrong: one method moves.
2. **The document stays the only record of the choice.** Alternative: a switch held in the engine that
   overrides the file. Trade-off: two places that can disagree about whether the autopilot is fed. Cost if
   wrong: a format change, which pre-alpha allows.
3. **Keeping comments needs `toml_edit`, a new dependency with its own ADR.** It comes from the `toml`
   project and is MIT or Apache-2.0. Alternative: rewrite the file from its parsed values with `toml`,
   which drops the user's comments. Recommendation: `toml_edit`, proposed in an ADR pull request before the
   code. Cost if wrong: comments are lost, or one dependency to remove.
4. **All three fields in one call.** Alternative: one call for each sentence. One call cannot leave a half
   set behind, and a client reads the current set first. Cost if wrong: an API change.
5. **Who may call it** is whoever the starting program hands the trait to, as for alerts. Grants, defaults
   and a stored record of changes are #317. Cost if wrong: none before a network or MCP server exists.

## Design

No UI (#620 is the screen). `engine-api`: the types, `Engine::outputs` and `OutputControl`. `engine`: the
states from the course output and relay, the document writer and the call on the handle. The command-line
tool does not change.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test module |
| --- | --- |
| 1 to 4, 6, 8 to 10 | `crates/engine/tests/outputs.rs` |
| 5 to 7 | `engine::inputs::documents::tests` |
| 11 | a `compile_fail` doctest in `engine-api` |

## Out of scope

- Changing any other field, and adding or removing connections: #275.
- One watchdog or one each, and a type that only the engine can make for the guard's origin: #150.
- Which client is granted what: #317.
