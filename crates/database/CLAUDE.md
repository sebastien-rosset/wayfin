# database

The SQLite stores of the engine (ADR-0032), one file for each. Only `engine` and
`chart-compiler` depend on it.

- A file that cannot be read, or of another schema version, is left as it is: nothing is written to it.
- A change is one transaction, and counts itself in `meta.changes`, which the copy is made by. A long
  track is the exception (`library/long.rs`): it is added and deleted in several, and `track.whole` keeps
  it out of every operation meanwhile. A query of `track` must ask for `whole`.
- No migration before pre-release (ADR-0030): a schema change raises the version.
- What a thing may hold is checked in the crate that models it (`route`), not here.
