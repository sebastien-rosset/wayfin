# SPEC-0162: statements for records

- **Charter job:** Navigate
- **Issue:** #507 (part of #497)
- **Decisions:** ADR-0035; SPEC-0139 (statements of values)

## Problem

Values reach the engine as statements. AIS targets, received courses, calls, man overboard, the datum,
engine status words and device alerts arrive as types of their own, so nothing downstream (relaying,
writing) can treat what was read one way.

## What changes

- The record types are part of `engine-api`. `navcore::received_course::Statement` is `CourseReport`.
- `engine_api::Content` has a `Record` variant. Its subject is the station for AIS
  (`urn:mrn:imo:mmsi:` and nine digits), and the own vessel otherwise.
- Every `ingest::receive::Received` that says something about the boat or another station gives its
  statements, and the engine applies statements only.

## Acceptance criteria

1. Each kind of line or message that gave a record gives a statement with that record, its subject and its
   source.
2. A message that says nothing gives no statement.
3. The behaviour of the engine does not change: the existing tests pass, and the store locks differ only by
   the printed names of the renamed types.

## Out of scope

- Writing records to a network (#595).
