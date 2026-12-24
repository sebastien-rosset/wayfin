# database

The SQLite stores of the engine (ADR-0032), one file for each. Only `engine` depends on it.

- A file that cannot be read, or of another schema version, is left as it is: nothing is written to it.
- A change is one transaction, and counts itself in `meta.changes`, which the copy is made by.
- No migration before pre-release (ADR-0030): a schema change raises the version.
- What a thing may hold is checked in the crate that models it (`route`), not here.
