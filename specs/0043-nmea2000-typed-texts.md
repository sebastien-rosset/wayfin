# SPEC-0043: NMEA 2000: typed decoders for the PGNs made of texts

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew what the boat's devices say about themselves and what they report, I want the
installation notes, the engine's static data and the text of an alert as plain values, so that a device list
can show who installed what and which engine is which, an alert can be shown in words, and a text that is
missing or empty is never shown as a name.

## Coverage goal

Part of #81, seventh group: the PGNs that need the variable-length strings of SPEC-0042.

| PGN | Name | Value |
|---|---|---|
| 126998 | configuration information (fast packet) | `ConfigurationInformation` |
| 127498 | engine parameters, static (fast packet) | `EngineStatic` |
| 126985 | alert text (fast packet) | `AlertText` |

The alert PGNs other than the text (126983, 126984, 126986, 126987, 126988) have no string and are later items
of #81. Reading an alert's text starts nothing: raising, silencing and acknowledging an alert belong to the
alert manager, and nothing here sends a message.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the three numbers
   (when `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **126998.** `ConfigurationInformation { installation_description1, installation_description2,
   manufacturer_information }`: three `Option<String>`, each without padding and `None` when empty or not in the
   message (Decision 3). A payload that is cut inside a text gives `None` for that text and for the ones after
   it, and keeps the ones before it.
3. **127498.** `EngineStatic { instance, rated_speed, vin, software_id }`: `instance` the number as sent (the
   two values of `ENGINE_INSTANCE` are the first two of a number, as for 127488), `rated_speed` in radians per
   second, `vin` and `software_id` as for 126998.
4. **126985.** `AlertText { alert_type, alert_category, system, sub_system, alert_id, data_source,
   data_source_instance, data_source_index, occurrence, language, description, location }`:
   - `alert_type` an `AlertType` (emergency alarm, alarm, warning, caution: the four of `ALERT_TYPE`) and
     `alert_category` an `AlertCategory` (navigational, technical); a code outside the table is `None`;
   - the system, sub-system, instance, index and occurrence as numbers as sent, `alert_id` as a `u16`;
   - `data_source` the ISO NAME of the device that raised the alert, as one little-endian `u64` (as in
     `AddressClaim.name`), `None` when all 64 bits are ones (Decision 5);
   - `language` the number of `ALERT_LANGUAGE_ID` as sent (Decision 2), `description` and `location` the two
     texts, as for 126998.
5. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from a
   short payload, is `None`; never zero, never the last value. A code not in a lookup's table is `None`.
6. **Texts.** A text is as `pgn::decode` gives it (SPEC-0042): either framing of a `STRING_LAU`, UTF-8 or
   Latin-1, UTF-16 when the control byte says so; the padding is already removed. A text whose control byte is
   not known is `None`.
7. Values are checked against the vendored definitions: each test builds the payload from the database's bit
   layout (`pgn::definitions`) and the string framing of SPEC-0042, not from a second copy of them.
8. The `n2k_typed` fuzz target covers the three numbers: the rated speed is finite and non-negative, and a text
   is never empty.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The alert's type and category are named; the alert's system and sub-system are numbers.** The type has four
   values and the category two, both stable and what a display needs to colour an alert. The system and
   sub-system numbers are assigned by the maker of the device and mean nothing in general. Alternative: names
   for everything. Trade-off: a table copied here is one more thing to keep right, and a wrong name on an
   alarm is worse than a number. Cost if wrong: a table later.
2. **The language is the number of `ALERT_LANGUAGE_ID`, not a name.** The table has 20 languages; what a display
   needs is to pick the text in the language of the crew, which is a comparison with a number. Alternative: an
   enum of 20. Trade-off: 20 names to keep right for a comparison that a number does as well. Cost if wrong: an
   enum later.
3. **Empty text is absent, as in SPEC-0040.** An installation note that was never filled in is sent as an
   empty string. Alternative: `Some("")`. Trade-off: a device list would show an empty line as if the owner had
   written one. Cost if wrong: one comparison.
4. **The rated engine speed is in radians per second.** The database gives it in revolutions per minute and
   `pgn::decode` converts every unit to SI (SPEC-0027); the head converts back. Cost if wrong: none.
5. **An ISO NAME of all ones in an alert is "no device".** A 64-bit field of all ones is "not available" everywhere
   else in the database, and a NAME that really is all ones cannot be claimed on the bus. Alternative: keep it as
   sent. Trade-off: an alert would show a device that does not exist. Cost if wrong: one comparison.
6. **Three PGNs in one pull request.** The repository's rule is one spec item per pull request; the three share
   the string reading of SPEC-0042 and the text helper, and none is large. Cost if wrong: split the pull request.

## Design

No UI. `ingest::n2k::typed::texts`, re-exported from `ingest::n2k::typed`: the structs
`ConfigurationInformation`, `EngineStatic` and `AlertText`, the enums `AlertType` and `AlertCategory` (each with
`from_code`) and one function per PGN. The helpers of SPEC-0028 and SPEC-0040 are shared.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/texts/tests.rs`: for each PGN a payload built with `pgn::definitions` and the framing of the strings;
every code of the lookups and the codes beyond them; every field's unknown, out-of-range and reserved values;
the texts empty, with padding, in both framings, cut short and with an unknown control byte; short payloads; a
loop over the three numbers for panics.

Existing test that changes, and why: `only_the_number_itself_is_typed` (`typed/control/tests.rs`, SPEC-0041) uses
126998 as a neighbour that is not typed; it is typed now, so the test uses 126983 (an alert PGN that stays
untyped here). Nothing is weakened: the same check on another untyped number.

## Out of scope

- The other alert PGNs (126983, 126984, 126986, 126987, 126988), the route and waypoint list (129285), the AIS
  PGNs and the rest of #81: later specs, listed there.
- Names of the 20 languages and of the systems of an alert: Decisions 1 and 2.
- Mapping into the store and the alert manager: #121 and the alert design.

## Sources

The vendored canboat 9.2.0 database: the field layouts of the three PGNs and the lookup tables `ALERT_TYPE`,
`ALERT_CATEGORY`, `ALERT_LANGUAGE_ID` and `ENGINE_INSTANCE` (legal question in SPEC-0026 Decision 6). No NMEA
standard was read or copied.
