# SPEC-0081: NMEA 2000 sources are devices, not addresses

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0013, ADR-0014
- **Builds on:** SPEC-0064

## User story

As a skipper with several devices on the NMEA 2000 bus, I want a value to be attributed to the device that sent
it even after the devices have taken new addresses, so that a choice of source, or a warning that a receiver is
not measuring, stays with that device.

## Rules

- A device's NAME is the 64 bits of its ISO address claim (PGN 60928).
- From the claim on, the sources of what it sends at that address are named
  `nmea2000:<connection>:n<NAME in 16 hex digits>:<pgn>` (with `.<instance>` as in SPEC-0064). Until a claim of
  an address is heard, they are named by the address, as before.
- A claim moves the NAME to that address: the address it held before is unnamed until it is claimed again, and
  the device that held the claimed address before is no longer there.
- A claim from address 254 (the device could not claim one) names no address, and takes away the NAME's old one.
  A claim with an unknown NAME takes away the name of its address.
- What a device said about its fix (SPEC-0064, "not live") follows it to its new address. What was said at an
  address before its claim was heard belongs to the device that claims it.
- When a claim changes who is at an address, what was sent under the old naming is taken out, as for a
  connection that is removed (SPEC-0077): not shown as live, until it is heard again. A device that only
  moved keeps its sources.
- What was said about a fix at an address also holds for whoever is at it after the claim, so that a claim
  cannot make an estimated position live.
- A connection keeps at most 512 names. A further one is not used, and its device is named by its address.

## Acceptance criteria

1. **Given** claims from two devices, **when** they swap addresses, **then** every value of each keeps its source.
2. **Given** no claim, **then** sources are named by the address.
3. **Given** a claim from a new device at an address that was claimed, **then** its values have its own name.
4. **Given** a claim from 254 or with an unknown NAME, **then** the old address of that NAME is unnamed.
5. **Given** a fix said to be not live, **then** the device's 129025 and 129026 are voided at its new address too,
   and also when the claim came after the 129029.
6. AIS messages are attributed in the same way.
7. **Given** a gateway line with a claim, **then** it gives the store nothing and is not counted as unsupported.
8. No sequence of claims and messages panics; the names kept are bounded.
9. **Given** values in the store from an address, **when** its claim renames it, **then** they are no longer
   selected at the next tick.
10. **Given** a fix said to be not live, **then** no claim that takes the name from the address (a short or
    unknown one, 254, another device) makes the 129025 or 129026 of that address live within the 10 s.
11. **Given** a device's product information (PGN 126996), **then** `engine-api` gives the device with its
    model identifier as the product's name, and its serial code, under the start of its sources' names, so that
    a client can name any of its sources. A device that has not said, or whose model identifier is empty, is
    not given.
12. **Given** product information heard at an address before its claim, or a device that claims another
    address, **then** the name stays with the device. A device whose NAME holds no address is not given.
13. No product information panics, holds a control character in what is given, or grows the list past 512
    devices on a connection.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The engine only listens.** It does not ask for claims (ISO request), so a device that claimed before the
   connection opened keeps its address as its name until it claims again. Alternative: send the request, which
   transmits on the bus (ADR-0013 output rules, #150). Cost if wrong: after a restart of the app, names are
   addresses until the next claim.
2. **The first claim changes a source's name** from the address to the NAME, and takes the old source out at
   once, so the value is absent until the device's next message (100 ms for a rapid position). Alternative:
   let the old source time out, which shows its last value as live for seconds, also when the device has since
   said it is estimating. Recommendation: take it out. Cost if wrong: a gap of one update after the claim.
3. **At most 512 names per connection**: a bus holds 252 addresses, so this is two whole buses. It stops a
   faulty sender from filling the store with sources (SPEC-0082). Alternative: forget the names not heard for
   longest, which is more state for a case no boat has. Cost if wrong: after 512 different devices on one
   connection, a new one is named by its address until the connection is opened again.
4. **A newcomer at an address inherits "not live" for up to 10 s**, or until its own live 129029. Alternative:
   believe the newcomer at once; a competing claim would then make an estimated position live. Cost if wrong: a
   position of a new device is missing for one GNSS message.

5. **A device is named by what it was last heard to say.** The engine asks only where it is a device of the
   bus (SPEC-0190, criterion 14); elsewhere, on a bus where nothing asks, no product name is known. `engine-api` gives the devices beside the values and does
   not change the sources' names, which priority settings are written against. Alternative: put the product
   name into the source's name; a setting would then stop matching when the name is first heard.

## Design

No UI. `ingest::mapping::n2k::Mapper` keeps the names; `ingest::receive::Gateway` hands it the claims.

## Budgets

None of `goals/budgets.toml` changes.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 6, 8 | `ingest::mapping::n2k::tests` | unit, property |
| 7 | `ingest::receive::tests` | unit |
| 11 to 13 | `ingest::mapping::n2k::tests::products`, `engine` `inputs::tests::products` | unit |
| 13 | the `n2k_map` fuzz target | fuzz |
| 8 | the `n2k_map` fuzz target | fuzz |

## Out of scope

- Asking devices for their claims, and keeping names across restarts: #294.
- Asking a device for its product information is done only where the engine is a device of the bus: SPEC-0190,
  criterion 14. A connection that only listens asks nothing.
