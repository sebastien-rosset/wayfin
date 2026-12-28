# SPEC-0057: NMEA 2000: the project's supplement to the canboat definitions

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0026 (decision 5, proposed in #226), ADR-0024

## User story

As someone whose boat has a device that canboat does not describe, or describes wrongly, I want the project to
carry that definition itself, so that the crew sees the right value in the right unit without waiting for
another project's release.

## Coverage goal

Part of #81. This spec adds the mechanism. It adds no definition: the first one comes with the device or the
log that calls for it.

## Acceptance criteria

1. `data/nmea2000/supplement.json` holds two lists, `definitions` (whole definitions, with canboat's key
   names) and `corrections`. Both start empty, and with both empty the generated tables do not change. SPEC-0176 adds a
   third list, `fields`, for reserved bits of J1939 definitions.
2. Every entry has a `source`: `kind` (`manual`, `public-reference` or `capture`), `reference` (a URL, or the
   device's make, model and firmware for a capture) and `date`. `tools/gen_pgn_tables.py` fails on an entry
   without them.
3. **Additions.** An added definition appears in the catalogue (with transmission, priority and length) and,
   when its layout is one the generator reads, in the field tables. It follows the same checks as a canboat
   definition. The generator fails when the database or the supplement already has a definition with that PGN
   that it cannot be told apart from: two definitions are told apart only when some bit position has a match
   value in both and the values differ. It also fails on a repeated id within a PGN.
   An added field may take the names of one of the database's tables (`LookupEnumeration`); the generator
   fails on a table that the database does not have.
4. **Corrections.** A correction names the PGN, the definition id, the field id, the key (`Unit`,
   `Resolution`, `Offset`, `Signed` or `Name`), the value it replaces (`was`) and the new one (`now`). The
   generator fails when the target does not exist, when canboat's value is not `was`, or when two corrections
   name the same key of the same field. It also fails on a `Unit` that canboat uses nowhere and that is not one
   of the SI units the project adds (`m/s2`, which `pgn::to_si` knows; the decoder would pass any other through
   unconverted), and on a correction to a definition that is left out of the field tables (it
   would have no effect).
5. When the supplement has entries, the generated files name it and its SHA-256, and each supplemented row is marked with a comment
   that gives its source.
6. `--check` fails when the generated files do not match canboat plus the supplement.
7. A file that is missing, is not valid JSON or has an unknown key fails the generator with the reason.
8. The fuzz target of `pgn::decode` reaches an added definition.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The format follows canboat's key names.** Alternative: our own, friendlier schema. Trade-off: ours needs a
   translation layer that can itself be wrong, and makes offering an entry back to canboat harder.
   Recommendation: canboat's names. Cost if wrong: convert one small file.
2. **A correction states the value it replaces.** Alternative: override silently. Trade-off: after a canboat
   upgrade a silent override can undo an upstream fix without anyone seeing it. Recommendation: state it.
   Cost if wrong: one more key per entry.
3. **JSON, in `data/nmea2000/`.** Alternative: TOML, which allows comments. Trade-off: the generator already
   reads canboat as JSON, and `source` carries what a comment would. Recommendation: JSON. Cost if wrong: a
   rename and a parser line.
4. **No new tables of value names (lookups) yet.** An added field may use one of canboat's. Names for lookup values are #161, for canboat's fields too.
   Recommendation: add them to the supplement when #161 is designed. Cost if wrong: a later key.

## Design

No UI. `tools/gen_pgn_tables.py` reads the supplement and merges it before rendering. Nothing at run time
changes.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`tools/tests/test_gen_pgn_tables.py`, with fixture databases and supplements: each failure of criteria 2 to 4
and 7, an added definition in both tables, each correctable key, and unchanged output for an empty supplement.

## Out of scope

- Loading definitions at run time (#227).
- New tables of value names (#161).
- Sending findings to canboat: done by hand, entry by entry.

## Sources

No message layouts. The key names are those of the vendored canboat 9.2.0 database.
