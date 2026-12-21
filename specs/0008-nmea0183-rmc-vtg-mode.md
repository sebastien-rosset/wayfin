# SPEC-0008: NMEA 0183 RMC and VTG: mode indicator and navigation status

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the navigation state, I want an RMC or VTG that a receiver marks as simulated, typed in by hand,
estimated or not valid to be returned as void, and the mode of a good one kept, so that a simulated
or hand-typed position is never shown as a live fix.

## Coverage goal

This closes #101. SPEC-0005 decodes an RMC from its status field alone and a VTG from the mode `N`
alone, so an RMC with status `A` and mode `S` (simulator) comes out as an ordinary fix. SPEC-0007
set a rule for the sentences it added (GLL, GNS, THS) with the same types and letters; this spec uses
them for RMC and VTG too, but is **stricter**: GLL, GNS and THS keep `E`, `M` and `S` as typed modes
and void only `N` and unknown letters, while RMC and VTG void `E`, `M` and `S` as well. Making the
five agree is #108. It is not a new sentence, so it is one entry changed in `SUPPORTED` for each of
the two, not a new group of #80.

## Scope

Extends `ingest::nmea0183::parse`. It changes SPEC-0005 criteria 2, 6 and 16 only as far as the
criteria below say, and SPEC-0005 carries a pointer to this spec. Everything else in SPEC-0005 and
SPEC-0007 applies unchanged, in particular the rule of SPEC-0007 "Mode indicators": **data is used
only when the sender says it is valid.** The mode letters are those of `PositionMode`. Here the ones
that say the fix is live are `A` autonomous, `D` differential, `F` RTK float, `P` precise and `R`
RTK integer; `E` estimated, `M` manual input, `S` simulator and `N` data not valid are not, and
neither is any other letter. This is stricter than SPEC-0007, where `E`, `M` and `S` count as valid
(Decisions 1, #108).

Public type changes (the crate is not published; callers are the tests):

- `RmcData::mode: Option<PositionMode>` and `RmcData::navigation_status: Option<NavigationStatus>`.
- `VtgData::mode: Option<PositionMode>`.

## Acceptance criteria

Examples are the RMC and VTG of SPEC-0005 with the extra fields appended
(`$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W,A` and
`$GPVTG,084.4,T,,M,022.4,N,041.5,K,A`).

1. **Given** an RMC with status `A` and a mode of `A`, `D`, `F`, `P` or `R`, **then** it is valid
   exactly as in SPEC-0005 criterion 1 and the mode is kept as typed.
2. **Given** an RMC with status `A` and a mode of `N`, `E`, `M` or `S`, a letter that is not listed
   above, or more than one character, **then** it is void: no position, speed, course, variation or
   mode, whatever those fields contain (a malformed position is not an error), and the time and date
   are kept, as in SPEC-0005 criterion 2.
3. **Given** an RMC with status `A` and the mode field empty or missing (the eleven fields that
   NMEA versions before 2.3 sent), **then** it is valid and the mode is absent. An RMC whose status
   is anything but `A` is void whatever its mode (SPEC-0005 criterion 16, unchanged).
4. **Given** a valid RMC with a thirteenth field (NMEA 4.1 navigation status), **then** it is
   decoded as in GNS (SPEC-0007 criterion 8): `S` safe, `C` caution, `U` unsafe, `V` not valid, empty
   is absent, any other letter is rejected as an invalid indicator. A status of `C`, `U` or `V` does
   not make the sentence void: what to do with it is the store's decision (#69). A void RMC does not
   read the field. An RMC has eleven to thirteen fields; any other count is rejected as before.
5. **Given** a VTG with a mode of `A`, `D`, `F`, `P` or `R`, **then** it is valid as in SPEC-0005
   criterion 6 and the mode is kept; **given** a mode of `N`, `E`, `M` or `S`, a letter not listed,
   or more than one character, **then** it is void and nothing else is read (a unit letter that
   is wrong is not an error in a void sentence); **given** the mode empty or missing (the eight fields
   of NMEA versions before 2.3), **then** it is valid and the mode is absent.
6. **Given** the sentences of criteria 1 to 5 with any supported talker, **then** the result is the
   same apart from the talker (SPEC-0005 criterion 11); the decoder never panics on any input
   (criterion 13), and the existing fuzz target covers both sentences (ADR-0023).
7. **Given** the existing tests of RMC and VTG, **then** they pass unchanged except those that
   assert the behaviour that criteria 1 to 5 replace: `vtg_mode_n_is_void` (modes `E` and `S`
   were valid) and `newer_version_extensions_are_ignored` (extra RMC fields were ignored). Each
   change is stated in the pull request, with why.

## Decisions

1. **`E`, `M` and `S` make an RMC or VTG void.** #101 proposed keeping them as typed values.
   *Correction made when implementing:* the first version of this decision said SPEC-0007 voids them
   for GLL, GNS and THS. It does not: those keep `E`, `M` and `S` as typed modes and void only `N` and
   unknown letters, so the five sentences now disagree (#108). RMC and
   VTG stay strict because a simulated or hand-typed position must never come out as a fix, and a
   receiver that follows the standard sends status `V` with these modes in any case, so only
   self-contradicting sentences change. Alternative: keep them as typed values, as GLL, GNS and THS
   do. Trade-off: that keeps dead-reckoned positions, but a simulated fix then reaches the store as
   data that every consumer must remember to check, and the store (#69) does not exist yet.
   Recommendation: void, until #69 says what a mode means for the store. Cost if wrong: a
   dead-reckoned RMC with status `A` is dropped; one criterion to relax. Making the five sentences
   agree is a decision for the maintainer (#108).
2. **An empty mode with status `A` is valid.** Receivers before NMEA 2.3 sent no mode;
   dropping a sentence for lacking one would lose every position from old equipment. An empty
   field is read the same way. Same as GLL.
3. **A navigation status other than `S` does not void the sentence.** It reports whether the
   position is safe for navigation, an input to alerts, not to whether the data exists. Kept so the
   store can decide (#69).

## Sources

Public references only (ADR-0026): those of SPEC-0007, which lists them (gpsd's NMEA page for RMC
and VTG field layouts and the mode letters, Furuno and Simrad manuals for the rule that status is `V`
for every mode but `A` and `D`, Trimble and Signal K for the mode letters of the newer positioning
systems). Nothing new was read for this spec. The RMC navigation status is not described by any
source read so far; criterion 4 assumes the letters of the GNS field (SPEC-0007 criterion 8, from
Signal K's GNS hook) and is the one to review first. If a public reference shows a different
meaning, the criterion changes before the code does.

## Design

No UI. Results are checked as data.

## Budgets

`testing.mutation_score_min.ingest` (0.85) and the line-coverage floor of `ingest` apply; the
mutation-on-diff job of ADR-0025 runs on the pull request. No performance budget.

## Tests

In `crates/ingest/src/nmea0183/parse/tests.rs`. The names are the plan; the implementation pull
request may add more.

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 | `rmc_valid_modes_are_kept` | unit |
| 2 | `rmc_void_when_mode_says_so`, `rmc_void_by_mode_reads_nothing_else` | unit |
| 3 | `rmc_without_a_mode_is_valid`, `rmc_status_other_than_a_is_void` (existing), `rmc_void_when_mode_says_so` | unit |
| 4 | `rmc_navigation_status`, `field_count_and_extensions` (existing, now with a thirteen-field RMC) | unit |
| 5 | `vtg_valid_modes_are_kept`, `vtg_void_when_mode_says_so`, `vtg_without_a_mode_is_valid` | unit |
| 6 | `talker_independent` (with a full RMC), `never_panics_on_*` (now probing the mode and status fields), `crates/ingest/fuzz/fuzz_targets/nmea0183_parse.rs` | unit / property / fuzz |
| 7 | `vtg_mode_n_is_void`, `newer_version_extensions_are_ignored` (changed, said in the PR) | unit |

## Out of scope

- What the store does with a void sentence, or with navigation status `Caution` or `Unsafe`: #69
  (SPEC-0006).
- The other sentences of #80, one spec per group.
