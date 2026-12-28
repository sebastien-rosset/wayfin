# SPEC-0176: J1939 messages from engine gateways

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0026 (decision 6), ADR-0023
- **Issue:** #491, #675
- **Builds on:** SPEC-0027 (field tables), SPEC-0057 (supplement), SPEC-0128 (generated messages), SPEC-0140 (rules)

## User story

As the crew of a boat whose engine gateway passes J1939 messages onto the NMEA 2000 network, I want the
engine's speed, load, hours, temperatures, pressures, fuel rate and faults to be read, and a sensor that
has failed to be read as no value, so that nothing on board takes a fault code for a measurement.

## Coverage goal

Every definition of canboat 10.1.0's J1939 database whose number the NMEA 2000 database does not define:
39 definitions, among them the 17 messages of #491. A client of the library reads each through
`ingest::n2k::pgn::decode` and the generated messages. Nothing new reaches the data store; that is #492.

## Acceptance criteria

1. **Source.** `third-party-data/canboat/canboat-j1939-10.1.0/` holds `canboat-j1939.json` and `LICENSE`,
   pinned in `third-party-data/sources.json`, and the generated files name its version and SHA-256.
2. **What is taken.** The generator adds every J1939 definition whose PGN has no definition in the NMEA 2000
   database, leaving out the fallback definitions of whole ranges. It adds the value names those
   definitions use. It fails when a name table exists in both databases with different contents, or when
   the J1939 file is missing or does not say it is the J1939 protocol.
3. **The messages of #491.** Given a payload of each of PGN 61443, 61444, 64776, 64946, 65188, 65201,
   65214, 65226, 65253, 65262, 65263, 65266, 65269, 65270, 65271, 65272 and 65276, `decode` gives its
   fields in SI units (rad/s, K, Pa, m3/s, s, ratio), and each has a generated message.
4. **No value is not a value.** In a J1939 definition, a numeric or duration field of 8 bits or more whose
   top byte is `0xFF` is not available, `0xFE` is an error (out of range) and `0xFB` to `0xFD` are
   reserved. So a 16-bit temperature sent as `00 FE` is out of range, not 2032 K. In a 2-bit state, or a
   shorter measurement with a unit, all ones is not available and one less is an error. The selected and
   current gear (up to 126, sent as `0xFB`) and source addresses keep canboat's range. A group function that
   names a J1939 number reads the same way. NMEA 2000 definitions are read as before.
5. **Writing.** The encoder writes "not available" in a J1939 field as all ones, and refuses a quantity
   whose raw number would fall where criterion 4 reads no value.
6. **Fault codes.** In PGN 65226 the SPN is the whole 19-bit number (the 16 low bits and the 3 high bits),
   named when the database has a name for it. A code with the conversion method bit set has an older
   layout, so its SPN is refused and its failure mode, occurrence count and conversion method are kept.
   Every code of a payload longer than 8 bytes is returned, up to the decoder's limit of repetitions.
7. **Fields canboat leaves reserved.** The supplement can name fields inside reserved bits of a J1939
   definition, each with a source (`fields`, a third list beside `definitions` and `corrections`). The
   generator fails when the definition is not from the J1939 database, when a field reaches outside a
   reserved field or overlaps another, or when an entry has no source. It names:
   - 65269: cab temperature, ambient air temperature, air inlet temperature, road surface temperature;
   - 65271: net battery current (1 A, offset -125 A), alternator current (1 A), charging system
     potential (0.05 V) and keyswitch battery potential.
8. **Fuel economy has a unit.** The instantaneous and average fuel economy of 65266 are read in m/m3
   (metres travelled per cubic metre of fuel), from km/L.
9. **Recordings.** Every J1939 message of the public recordings decodes without a failure, and the
   recorded fault codes and temperatures give the values their bytes state.
10. **Never panics.** The `n2k_decode` and `n2k_typed` fuzz targets reach every added definition with any
    payload.
11. **Nothing else changes.** Every NMEA 2000 definition decodes as before. (What of J1939 reaches the data
    store is SPEC-0196.)

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Which top bytes are no value.** The project refuses `0xFB` to `0xFF`. canboat refuses only the top
   three raw numbers, so it reads `00 FE` in a temperature as 2032 K. The public manual cited below states
   `0xFE` (error) and `0xFF` (not available); refusing `0xFB` to `0xFD` as well is this spec's choice.
   Trade-off: at most the top 2% of each field's range is lost, which no measurement of an engine reaches (coolant above
   210 °C, engine speed above 8031 rpm). Recommendation: refuse. If wrong: change one rule.
2. **All 39 definitions, not only the 17.** The other 22 (fuel used, gear, aftertreatment and more) cost no
   hand-written code. Alternative: only the 17, and a second change later. Recommendation: all.
3. **Fill reserved bits through the supplement.** Alternative: take canboat's partial 65269 and 65271 as
   they are. Trade-off: about 40 lines of generator against no ambient temperature. Recommendation: fill
   what two public sources agree on.
4. **Fault codes over several frames are not reassembled here.** A gateway that passes whole messages
   gives every code. A raw CAN connection gives only a single-frame 65226 (one code); two or more codes
   are sent with the ISO transport protocol, which is #454. Alternative: do #454 first. Recommendation:
   keep them apart: it also affects NMEA 2000.
5. **The charging system potential is 0.05 V a bit, by inference.** Its position (bytes 3 and 4) has a
   public source, but no source this project may use states its resolution. The two other voltages of
   the same message are 0.05 V a bit in two public sources. Alternative: leave the two bytes reserved.
   Recommendation: name it, so the voltage an alternator charges at is read. If wrong: the value is off
   by a constant factor, which a comparison with the battery voltage of the same message shows at once;
   nothing on board uses it yet (#492).

## Design

No UI. The generator reads the second database, merges the definitions it takes into the first and then
applies the supplement.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1, 2, 7 | `tools/tests/test_gen_pgn_j1939.py` | unit |
| 3, 4, 6, 8 | `crates/ingest/tests/j1939.rs` | unit |
| 5 | `crates/ingest/tests/j1939.rs`, `crates/ingest/src/n2k/pgn/encode/tests.rs` | unit |
| 9 | `crates/ingest/tests/j1939.rs` | replay |
| 10 | `crates/ingest/fuzz/fuzz_targets/n2k_decode.rs`, `n2k_typed.rs` | fuzz |
| 11 | the existing behaviour locks (`n2k_behaviour.rs`, `n2k_store_behaviour.rs`) | replay |

## Out of scope

- Using the values: store paths, alarms from fault codes (#492).
- Reassembling the ISO transport protocol (#454).

## Sources

- canboat 10.1.0, `docs/canboat-j1939.json` (Apache-2.0): every layout not listed below.
- Scania, "CAN Communication Specification for FMS" (public manual,
  https://bodybuilder.scania.com/content/dam/bodybuilder/local-page/thailand/CAN_Communication_Specification_for_FMS.PDF):
  the temperatures of 65269, the unit of fuel economy, and the error and not available values.
- voltage-j1939 (MIT or Apache-2.0, https://github.com/EvanL1/voltage-j1939): the same temperatures and
  unit, a second reading.
- Hatz H50 CAN protocol (public manual,
  https://dsp.hatz.com/images/docu-files/SPNFMI-CAN/H50_CAN-Protokoll.pdf): the keyswitch battery
  potential of 65271.
- tractorhacking, PGN 65271 (CC BY 4.0, https://tractorhacking.github.io/idinfo/18FEF700.html; it cites
  no origin for its layout): the positions and lengths of the net battery current, the alternator current
  and the charging system potential.
- voltage-j1939: the scale of the two currents and the offset of the net battery current. Its own
  positions and lengths for them differ and are not used.
- Faria Beede, datasheet 548941a (public manual,
  https://fariabeede.com/site_manuals/beede_datasheets/548941a.pdf): the net battery current reaches
  -125 to 125 A, which is what one byte gives at that scale and offset.
