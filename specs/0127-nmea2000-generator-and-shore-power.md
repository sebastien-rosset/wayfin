# SPEC-0127: NMEA 2000: generator, shore power and bus AC quantities

- **Charter job:** Monitor
- **Issue:** part of #81
- **Builds on:** SPEC-0027 (field tables), SPEC-0052 (AC and DC power)

## User story

As the crew of a boat with a generator or shore power on NMEA 2000, I want its voltage, current, frequency,
power and energy as plain values in SI units, so that a panel can show them and one the sender does not have is
never shown as a number.

## Behaviour

PGNs 65001 to 65030 are typed. Each names a source (the bus, utility or shore power, the generator) and a part
(a phase, the average of the phases, or their total).

| Source | Basic quantities | Real and apparent power | Reactive power | Energy |
|---|---|---|---|---|
| Bus | 65003 A, 65002 B, 65001 C, 65004 average | | | |
| Utility | 65014 A, 65011 B, 65008 C, 65017 average | 65013 A, 65010 B, 65007 C, 65016 total | 65012 A, 65009 B, 65006 C, 65015 total | 65005 |
| Generator | 65027 A, 65024 B, 65021 C, 65030 average | 65026 A, 65023 B, 65020 C, 65029 total | 65025 A, 65022 B, 65019 C, 65028 total | 65018 |

| Value | Fields |
|---|---|
| `AcBasicQuantities` | source, part, line-to-line and line-to-neutral volts, hertz, amperes (the bus sends none) |
| `AcRealPower` | source, part, watts, volt-amperes |
| `AcReactivePower` | source, part, reactive volt-amperes, power factor, leading or lagging |
| `AcEnergy` | source, exported and imported joules |

## Acceptance criteria

1. `typed` returns the variant of the table, with its source and part, for each of the thirty numbers.
2. Watts, volt-amperes and reactive volt-amperes are the raw number less 2 000 000 000: negative below it.
3. **Absent stays absent.** A field that is unknown, out of range or reserved, outside its range or table, or
   missing from a short payload, is `None`. An all-ones power is absent, never −2 000 000 001 W.
4. A power factor outside ±1 is absent. The direction is leading (0) or lagging (1); "error" (2) is absent.
5. The `n2k_typed` fuzz target covers the thirty numbers.

## Decisions

1. **The generator reads these powers as unsigned.** The database marks them signed and also gives an offset of
   −2 000 000 000; its ranges and special values fit only an unsigned raw number. Read as signed, "not
   available" came out as −2 000 000 001 W. The generator now reads any field whose "not available" value does
   not fit its signed width as unsigned. Cost if wrong: a power near zero would be read about 2 GW off, which
   the first reading of a real generator would show.
2. **Four types with a source and a part**, not thirty. Alternative: one type per number. Cost if wrong: an API
   break in types with no users yet.

## Out of scope

Putting these values in the store, and showing them.

## Sources

The vendored canboat 9.2.0 database. No NMEA or SAE standard was read or copied.
