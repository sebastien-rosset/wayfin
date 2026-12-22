# SPEC-0040: NMEA 2000: typed decoders for the network and the identity of devices

- **Charter job:** Monitor
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014, ADR-0026

## User story

As the code that shows the crew which devices are on the boat's network and whether they are healthy, I want
the address claim, the product information, the heartbeat and the requests and acknowledgements of the
network as plain values, so that a device list can say what each device is, who made it and whether it is in
fault, and a value that is missing or impossible is never shown as a number or as a name.

## Coverage goal

Part of #81, sixth group: the network-management and identity PGNs.

| PGN | Name | Value |
|---|---|---|
| 59392 | ISO acknowledgement | `IsoAcknowledgement` |
| 59904 | ISO request | `IsoRequest` |
| 60928 | ISO address claim | `AddressClaim` |
| 126993 | heartbeat | `Heartbeat` |
| 126996 | product information (fast packet) | `ProductInformation` |

The address a device claims is the source address of the message (`Message.source`, SPEC-0024) and is not part
of these values. Nothing here sends a request or claims an address: these are values read from the bus.

## Acceptance criteria

1. `n2k::typed::typed(pgn, payload)` returns the variant of the table above for each of the five numbers
   (when `pgn::decode` gives a message) and keeps returning what it did for every other number.
2. **59904.** `IsoRequest { pgn }`: the number of the PGN requested, `None` when it is unknown or above 262143
   (Decision 4).
3. **59392.** `IsoAcknowledgement { control, group_function, pgn }`: `control` an `IsoControl` (acknowledge,
   negative acknowledge, access denied, address busy: the four of `ISO_CONTROL`), `group_function` the number
   as sent, `pgn` as for 59904.
4. **60928.** `AddressClaim { name, unique_number, manufacturer_code, ecu_instance, function_instance,
   device_function, device_class, system_instance, industry_group, arbitrary_address_capable }`:
   - `name` the eight bytes of the payload as one little-endian `u64`, as sent (what two claimants compare);
   - the numbers as sent, the manufacturer code and the function as numbers (Decision 1);
   - `device_class` a `DeviceClass` naming the 18 values of `DEVICE_CLASS`, `industry_group` an
     `IndustryGroup` naming the six of `INDUSTRY_CODE`, `arbitrary_address_capable` a `bool`.
5. **126993.** `Heartbeat { data_transmit_offset, sequence_counter, controller1_state, controller2_state,
   equipment_status }`: the offset in seconds as the database names it (Decision 3); the states
   `ControllerState` (error active, error passive, bus off) and `EquipmentStatus` (operational, fault).
6. **126996.** `ProductInformation { nmea2000_version, product_code, model_id, software_version,
   model_version, model_serial, certification_level, load_equivalency }`: the version as the number the
   database gives (for example 2.1), the four texts without padding and `None` when empty (Decision 5),
   `certification_level` a `CertificationLevel` (level A, level B), `load_equivalency` the number as sent.
7. **Absent stays absent.** A field that is unknown, out of range or reserved in the message, or missing from
   a short payload, is `None`; never zero, never the last value. A code not in a lookup's table is `None`.
8. Values are checked against the vendored definitions: each test builds the payload from the database's bit
   layout (`pgn::definitions`), not from a second copy of it.
9. The `n2k_typed` fuzz target covers the five numbers: every PGN number it returns is below 262144 and
   every number is finite.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The manufacturer code and the device function are numbers; the device class and the industry group are
   named.** The manufacturer table has 283 names and the device function depends on the class (an indirect
   lookup); naming them is the work of #161 and a wrong table shows the wrong maker. The class has 18 values
   and the industry group six, both small and stable. Alternative: names for everything now. Trade-off: a long
   table copied here is one more thing to keep right, and the number is enough to look a maker up. Cost if
   wrong: a name table later.
2. **The ISO NAME is kept as the raw 64 bits.** Two devices that claim the same address compare these 64 bits,
   and the unique number alone is not unique across makers. Alternative: only the parsed fields. Trade-off:
   one more field that duplicates the others, and the device list needs the one that identifies a device.
   Cost if wrong: a field removed.
3. **The heartbeat's first field keeps the database's name, `data_transmit_offset`, and is not interpreted.**
   The database describes it as an offset in transmit time and its explanation of the PGN says it reflects
   the transmission interval; the two do not agree and no allowed source settles it. Alternative: call it the
   interval. Trade-off: a wrong name makes a consumer compute a time-out from the wrong thing. Recommendation:
   the database's name, as sent. Cost if wrong: a rename.
4. **A PGN number above 262143 is absent.** The field is 24 bits wide and a PGN has 18; a larger value is not
   a number that exists. Alternative: keep it as sent. Trade-off: a device list would show a request for a
   PGN nobody can send. Cost if wrong: one comparison.
5. **Text keeps its characters and loses only the padding of the database's text fields** (zero, all-ones and
   `@`, as `pgn::decode` does), and empty text is absent. Spaces are characters. Alternative: trim spaces
   too. Trade-off: the sender's text is what a device list shows; trimming is a presentation choice. Cost if
   wrong: a `trim` in the head.
6. **Five PGNs in one pull request.** The repository's rule is one spec item per pull request; the five are
   the network's own messages and share the lookups and the PGN reader. Cost if wrong: split the pull request.

## Design

No UI. `ingest::n2k::typed::network`, re-exported from `ingest::n2k::typed`: the structs `IsoRequest`,
`IsoAcknowledgement`, `AddressClaim`, `Heartbeat`, `ProductInformation`, the enums `IsoControl`, `DeviceClass`,
`IndustryGroup`, `ControllerState`, `EquipmentStatus`, `CertificationLevel` (each with `from_code`) and one
function per PGN. The helpers of SPEC-0028 and SPEC-0037 are shared.

## Budgets

None of `goals/budgets.toml` applies.

## Tests

`n2k/typed/network/tests.rs`: for each PGN a payload built with `pgn::definitions`; every code of the lookups
and the codes beyond them; every field's unknown, out-of-range and reserved values; the PGN limit; the NAME
bits; the text with padding, empty and cut short; short payloads; a loop over every PGN number for panics.

## Out of scope

- The configuration information (126998), the command, request and acknowledge group (126208), the heading and
  track control (127237) and the other PGNs of #81: later specs, listed there.
- Names of manufacturers and of device functions: #161.
- Mapping into the store: #121.

## Sources

The vendored canboat 9.2.0 database: the field layouts of the five PGNs and the lookup tables `ISO_CONTROL`,
`DEVICE_CLASS`, `INDUSTRY_CODE`, `CONTROLLER_STATE`, `EQUIPMENT_STATUS`, `CERTIFICATION_LEVEL` and
`YES_NO_1BIT` (legal question in SPEC-0026 Decision 6). No NMEA standard was read or copied.
