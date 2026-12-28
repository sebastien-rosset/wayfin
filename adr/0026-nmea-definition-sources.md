# ADR-0026: Where NMEA definitions come from

- **Open:** a legal view on the canboat database, because its README says NMEA holds the copyright on the database it was reverse engineered from (see Context). Needed before the repository is made public (#40), not before the prototype. The same view has to
  cover canboat's J1939 database (decision 6), whose definitions describe SAE J1939.
- **Date:** 2026-12-21; J1939 definitions added 2026-12-27
- **Decider:** product owner

## Context

Broad NMEA support is a goal (#80 lists about 50 NMEA 0183 sentences, #81 about 40 NMEA 2000 PGNs
and groups of them). It needs field-level definitions: which field holds what, in which unit, with
what range and resolution. The project is MPL-2.0 and has a clean-room rule (CONTRIBUTING.md): no
code copied from GPL projects. #68 asks which sources the project may use.

What I found (I am not a lawyer, and some pages could not be read: see the end of this section):

- **The standards themselves** (NMEA 0183, NMEA 2000, IEC 61162-1) are sold by NMEA and IEC. Copying
  their text or tables is not an option. I did not consult them for SPEC-0005 and no one should
  paste from them.
- **canboat** (the NMEA 2000 PGN database, `docs/canboat.json` and `canboat.xml`) is in a repository
  licensed Apache-2.0, which is compatible with MPL-2.0 when its notice is kept. Its README states
  that the NMEA 2000 database is copyrighted by NMEA and that the project built its definitions by
  observing networks and from public sources. It states no separate licence for the database. It
  advises pinning a release, since major and minor versions change definitions.
- **gpsd's NMEA 0183 reference** (`NMEA.adoc`, in a BSD-2-Clause project) says the official standard was
  not consulted, that the 2007 edition was read to clarify some details, and that it relies on
  observed devices and capture logs. The page I could read does not give its own licence line; the
  project's licence is BSD-2-Clause.
- **Signal K's `nmea0183-signalk`** (Apache-2.0) is a parser for about 40 sentences, with no
  field-to-path table. The Signal K path names are already our data model (ADR-0013).
- **GPL navigation software** may be used as a black-box behavioural reference in tests, not read for code.

NMEA 0183 is small enough to write by hand: SPEC-0005 did six sentences from public knowledge of
their layout. NMEA 2000 is not: hundreds of PGNs with bit-level fields, scaled values, lookup tables
and variable repeats, which nobody should transcribe by hand.

Not read when this was written: canboat's `doc/definitions.md` (the fetch tool was rate limited), and
the end of gpsd's page. Both should be read before this ADR's `Open` item is closed.

## Options

For NMEA 0183:

1. **Write each sentence by hand** from public references, as SPEC-0005 did, and list the references in
   each spec. Clean room, slow, and one person's reading of a layout can be wrong.
2. **Generate from a vendored table** (gpsd's, say). Faster, but the table's licence and origin are
   unclear for the documentation, and the sentences are few enough that it saves little.

For NMEA 2000:

3. **Write each PGN by hand.** Avoids the licence question and cannot reach broad coverage: it
   conflicts with the goal in #81.
4. **Vendor canboat's definitions at a pinned release and generate Rust tables from them** with a script
   in `tools/`. The generated source is checked in with an Apache-2.0 notice. Reaches broad coverage
   and stays reviewable; accepts the residual risk that NMEA's claim over the database is valid.
5. **Read canboat at build time** (`build.rs` or a proc macro). No checked-in generated code, but the
   build then needs the data and a generator in every environment, and generated code cannot be
   reviewed in a pull request.
6. **Buy NMEA's standards and developer terms.** I have not checked their terms; standards of this
   kind are usually sold with terms against republishing, which an open repository would break.

## Decision

1. **NMEA 0183 definitions are written by hand** (option 1). The sources a spec may use are public
   references and observed device output: gpsd's NMEA reference, Signal K's parser and path names,
   manufacturers' public manuals, and captured logs the maintainer owns. They are read, not copied:
   the layout is restated in the spec and the code in our own words and structure. Never copy or
   paste text or tables from the NMEA or IEC standards, and never read the code of GPL projects. Each spec has
   a **Sources** section naming what its layouts were checked against.
2. **NMEA 2000 definitions come from canboat** (option 4). The source is vendored under
   `third-party-data/canboat/` at a pinned release (`third-party-data/sources.json`, so
   `fetch_third_party_data.py verify` checks it), with canboat's licence and a NOTICE. A script in
   `tools/` generates the Rust tables, which are checked in with an attribution header, and CI fails
   if they differ from what the script produces. Moving to a newer release is its own pull request
   and shows the definition diff.
3. **Proprietary and manufacturer-specific messages** are added one at a time, each with its source and
   reason in its spec, from the manufacturer's public documentation or canboat, never from a
   vendor's confidential documents.
4. **Test vectors** are built by hand, taken from captured logs the maintainer owns (with where they
   came from), or produced by our own encoder. They are not copied from another project's test
   suite, whatever its licence.
5. **The project keeps its own NMEA 2000 supplement, merged with canboat by the generator.** It holds
   what canboat lacks or has wrong: whole definitions it does not have, and corrections to a field (a unit, a
   resolution, an offset, a sign, a name). It is a file of its own that we write; the vendored canboat file
   is never edited. Every entry names its source: a manufacturer's public manual, a public reference, or
   traffic captured from a real device by the maintainer or a contributor who permits the use. The bans of
   decisions 1 and 3 apply: nothing from the NMEA or IEC standards, GPL code or a vendor's confidential
   documents. A correction states the value it replaces and an addition states a definition canboat does not
   have, so a canboat upgrade that changes either fails the generator and someone decides again. The
   supplement is merged when the code is generated; the running app does not load definitions from files.
   Loading them would make the file untrusted input to the decoder, would need the crew to be able to tell a value
   decoded from a file they added from one the project vouches for, and no owner has asked: a device that is
   missing is added to the supplement, where it is reviewed and tested for everybody (#227).

6. **SAE J1939 definitions come from canboat's J1939 database.** An engine gateway can put J1939 messages
   on the NMEA 2000 bus as they are (#491), and canboat's NMEA 2000 database does not define them. canboat
   publishes them in a second database, `docs/canboat-j1939.json`, under the same Apache-2.0 licence, from
   release 10.0.0. It is vendored at a pinned release like the first one, and the generator takes from it
   the definitions of the numbers that the NMEA 2000 database does not define. Both databases are taken
   from the same canboat release. The supplement of decision 5 covers J1939 too,
   including a field that canboat leaves as reserved in a message it defines only in part. Nothing is copied
   from SAE's standards or its Digital Annex.

## Consequences

- #68 is answered. #80 can proceed one spec per group. #81 and #82 can be scheduled once the
  generator exists, as a spec of its own: its first pull request builds the generator and one PGN.
- J1939 marks a number that is not a measurement differently from NMEA 2000: the whole top byte, not only
  the top two raw values. The decoder has to treat J1939 definitions by J1939's rule, or a sensor fault
  would read as a very high temperature.
- A supplement entry is under the project's licence, not canboat's. If the legal view removes canboat, the
  whole definitions in the supplement remain usable.
- The Apache-2.0 attribution is added to the NOTICE file when the first canboat-derived file lands
  (a NOTICE file does not exist yet; that pull request creates it).
- Before the repository is made public, the `Open` item above moves to #40's checklist: if the legal
  view is that the database cannot be embedded, option 3 or a fetch-on-first-run design replaces
  option 4, and the checked-in generated tables are removed from history.
- Spec review has one more question: does the Sources section show where each layout came from?

## Revisit when

A legal view on the canboat databases arrives; canboat's licence or its stated origin changes; the
NMEA standards become available under terms that allow open-source use; or a hand-written sentence
turns out to be wrong in a way that a vendored table would have prevented. Loading definition files at run
time is reconsidered when an owner has a device that cannot wait for a release, or whose definition may not be
published.
