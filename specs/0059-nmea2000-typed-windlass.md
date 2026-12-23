# SPEC-0059: NMEA 2000: typed decoders for the anchor windlass

- **Charter job:** Anchor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew what the anchor gear is doing, I want the windlass messages as values, so that
a panel can show rode out, direction and faults, and shows "not known" where the windlass did not say.

## Coverage goal

Part of #81, nineteenth group.

| PGN | Name | Value |
|---|---|---|
| 128776 | Windlass control status | `WindlassControl` |
| 128777 | Anchor windlass operating status | `WindlassOperatingStatus` |
| 128778 | Anchor windlass monitoring status | `WindlassMonitoringStatus` |

Reading only: nothing here sends a command or moves a windlass.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table for each of the three numbers and keeps
   returning what it did for every other number.
2. Rode length is in metres, line speed in metres per second, the command timeout and motor time in seconds,
   voltage in volts and current in amperes.
3. Each named lookup code becomes its value; a code with no name is `None`. The event bit fields are kept as
   sent, with a name for each bit the database names.
4. **Absent stays absent.** A field that is unknown, out of range or reserved, or missing from a short payload,
   is `None`; never off and never zero.
5. The `n2k_typed` fuzz target covers the three numbers. Tests build payloads from `pgn::definitions`.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The speed setting is the byte as sent, and 255 is `None`.** The database gives the field no scale and no
   "not available" value, but 255 is that value for single bytes elsewhere on the bus. Alternative: keep 255.
   Trade-off: a panel could show full speed where none was sent. Cost if wrong: a setting of 255 reads as
   unknown.
2. **An event field with every bit set is kept as sent.** The database gives bit fields no "not available"
   value, so a device that sends all ones would show every fault. Alternative: read all ones as `None`, which
   would hide a real case of every fault at once. Recommendation: as sent until a captured log shows such a
   device. Cost if wrong: false fault indications once a panel exists.
3. **All three are marked incomplete in the database** (the interval is what is missing) and are typed anyway
   (SPEC-0050 Decision 1). Cost if wrong: a layout change.

## Design

No UI. `ingest::n2k::typed::windlass`, re-exported from `ingest::n2k::typed`.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/windlass/tests.rs`: every field, every lookup code, the event bits, unknown and short payloads, a
loop for panics.

## Changes to existing tests

Three lists of numbers that are not typed named these three. They name 129045, 130320 and 130321 instead; the
assertions are unchanged.

## Out of scope

- Sending windlass commands.
- Storing or showing the values, and any anchor alarm.
- The rest of #81.

## Sources

The vendored canboat 9.2.0 database: layouts and lookup tables of the three PGNs (legal question in SPEC-0026
Decision 6). No NMEA standard was read or copied.
