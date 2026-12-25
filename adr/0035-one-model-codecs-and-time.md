# ADR-0035: One model for boat data, a codec for each protocol, and time in every statement

- **Date:** 2026-12-25
- **Decider:** product owner
- **Amends:** ADR-0013 (what an input hands to the store), ADR-0016 (history also holds other vessels)

## Context

The engine reads NMEA 0183 and NMEA 2000 and will read Signal K (#70). It will write all three
(#74, #150, #312, #206). Today each input maps its own messages to store paths and records, there is no
NMEA 2000 or Signal K encoder, and the store keeps the present only: the latest value of each path and the
latest report of each target.

The product needs the past and the future as well: tracks of other boats, predicted positions and CPA,
forecasts on a timeline, planned passages, replay. What an input hands to the store is the narrowest seam in
the engine: every mapping writes through it and every reader depends on what it keeps. Changing it after the
gate of SPEC-0138, the history and the encoders are built would mean changing all of them.

## Options

1. **Translate between protocols directly**, a converter for each pair. Quick for one case. Six directions
   for three protocols, each with its own live, age and loop rules.
2. **Make one protocol the internal form** (Signal K's JSON, or NMEA 2000 messages). No types of our own.
   What the chosen protocol cannot say is lost, and every rule is written against someone else's format.
3. **The engine's own model in the middle, and a codec for each protocol.** More to write at first. A new
   protocol is one codec, and each rule is written once.

For time: **add it later** (the store keeps "now"; history and predictions get their own interfaces when
they are built), or **say it in every statement from the start**. The first is less work now and changes
every mapping's signature later.

## Decision

Option 3, with time said from the start.

### Codecs

A codec belongs to one protocol and has two layers, each in both directions.

| Layer | Reading | Writing |
| --- | --- | --- |
| **Wire** | bytes to a message of that protocol | a message to bytes |
| **Meaning** | a message to statements | statements to messages |

- A **message** is faithful to its protocol: every field, and why a value is absent. Messages that mean
  nothing outside their protocol (device settings, group functions, most maker's messages) stay messages.
- A **statement** is in the engine's model and names no protocol. It is the only thing the meaning layer
  hands on and the only thing it writes from. Statement types live in `engine-api`, codecs in `ingest`.
- The meaning layer keeps state in both directions: sentences and messages that arrive in parts, names that
  complete a later message, sequence numbers for what is written.
- A **request** (acknowledge an alert, set a course, ask for product information) is not a statement. The
  codec turns it into an `engine-api` operation under the user's policy (ADR-0003), and a reply the bus is
  owed is written like any other message.
- No codec translates into another protocol's message. Signal K is a codec like the others: the model
  uses its paths and units (ADR-0013), not its JSON.
- Each codec lists what it can write and what it cannot. Reading what was written gives back every part the
  protocol can carry, within its resolution (a property test). What it cannot carry is in the list.
- Writing to a boat's network goes through the output guard (ADR-0013 rules 1 to 6).

### Statements

| Part | Says |
| --- | --- |
| **Subject** | what it is about: the own vessel; another station by a typed identity (MMSI, a sensor's track number, a UUID); a place; a waypoint or route |
| **Content** | a value of a path; a record (parts that are only true together, with their own replace rules); no valid data; ended or cancelled; withdrawn; an event |
| **Observation** | which other statements were made of the same instant by the same message or set, so a fix is never mixed |
| **Source** | who said it, with any source chain it came through |
| **Origin** | input, engine, plugin, AI or replay; set by the engine, never by a codec |
| **Received** | when the engine got it, on the monotonic clock |
| **Valid** | the sender's own claim of when it is true, an instant or a span, as much of it as the sender gives |
| **Basis** | measured, computed, estimated, predicted, planned, declared, manual or simulated |
| **If known** | accuracy; quality; raw, calibrated or derived with the calibration version (ADR-0013); the reference (datum, point on the boat, angle frame); when a forecast or plan was made, and by which model run |

An identity is kept as received. Saying that two identities are one vessel is a separate step that can be
undone.

### The store and time

One question, asked of past, present and future: *what is known about this subject, at this time?* Every
answer carries its valid time, basis, source and quality, so a reader cannot take a prediction for a
measurement.

**The clock that decides is the engine's monotonic one.** Freshness, order and failover use the receive time,
as today. A sender's time is a claim: many give only part of one, and many clocks are wrong. It marks a
report late only against earlier reports of the same sender. History is keyed by the receive time and placed
in UTC by the anchors of ADR-0016, so a clock that is set or jumps never reorders it.

| Part | Holds | Takes |
| --- | --- | --- |
| **Live** | the current value of each path and record, chosen among sources (as today) | see below |
| **History** | what was: the own vessel's selected calibrated and derived values (ADR-0016) and the motion received from other vessels | what Live took, and late reports, which never reach Live |
| **Future** | forecasts (ADR-0007), plans (ADR-0032), announced destinations and times | predicted and planned statements |

What Live takes depends on the subject:

- **The own vessel:** only what is measured or computed and not late (SPEC-0138, rule R2). Nothing with the
  origin AI or plugin. Replayed statements only in a replay, and never to an output.
- **Other stations:** their records, whatever their basis, shown with it: a target in dead reckoning is
  still on the chart and in the collision assessment, marked as such (as today).
- **Places** (buoys, shore stations): not Live. They are observations in the environment store (ADR-0007).

- **What another device or station predicts is stored**, in Future, with its source: an intended route (AIS
  1/27 and 1/28), a destination and arrival time, a radar's closest approach, a forecast.
- **What we extrapolate is derived, never a record.** A predicted position comes from the last motion, the
  time asked and the method. The engine may keep the result (a path ahead of a target, say) and reuse it
  for every redraw, but it belongs to the report it came from: a new report replaces it, a stale one ends
  it, and it never enters History. It is marked predicted and is never shown as live (ADR-0013, sparse
  targets). Collision assessment uses the same function. How it is kept is chosen by measurement.
- History never fills a gap, and a prediction is never written into it.
- History of other vessels survives a restart and is bounded per target and in all, by the device profile
  (ADR-0009). The lengths are settings.
- Where a lossless recording exists (ADR-0016; it is the user's choice, and not the default), history can be
  rebuilt when a codec learns to read more. Elsewhere, what was not read is lost.

## The design against real cases

| Case | How it goes |
| --- | --- |
| Recent track of an AIS target | motion records in History |
| Predicted position and CPA | derived from the last motion, kept until the next report |
| A ship's intended route (AIS 1/27) | a record with basis planned, in Future |
| Forecast wind along a route | Future: the environment store, asked by place and time |
| ETA to a waypoint | computed, basis predicted, with the passage plan |
| Destination and ETA a ship announces | a declared record of that station |
| A late satellite position of a race competitor | History only, with its accuracy; Live does not move |
| A GNSS fix that says dead reckoning | own vessel: not Live, kept in History with its basis |
| A void sentence, an alert that ends, a device that leaves | content: no valid data, ended, withdrawn |
| Radar targets without an MMSI | identity is sensor and track number |
| Writing one fix as RMC or 129029 | the statements of one observation |
| Replay of a passage | the recording through the same codecs, origin replay |
| Relay depth from 2000 to 0183 | statement from one codec, written by the other, under rule 6 |
| Relay AIS | record statements; needs the rule change of #496 |
| Acknowledge an alert from a display | a request, under policy |
| A thruster's proprietary status | a message; a statement only once the model has a place for it |
| A device canboat does not know | the supplement gives its message; a mapping gives statements |
| Signal K delta with a vendor path | a value statement; the path needs a contract (SPEC-0138) |

## Consequences

- The store's input changes from a path, a source and a report to a statement. This comes before the store
  gate (#501), history and the encoders, so each is built once. The type named `Statement` for received
  courses today is renamed.
- `ingest` mappings become the meaning layer of their codec and gain the writing direction. Nothing else
  reads a protocol message. The NMEA 0183 encoders and the output guard of SPEC-0022 move onto statements,
  and relaying replaces its rule that sensor sentences are never sent.
- AIS, routes and DSC become records that can be written as well as read; relaying them still needs
  ADR-0013 rule 6 changed.
- History is new work: a spec for target tracks and one for own values. Budgets for both (ADR-0016, open).
- Statements are larger than today's reports. SPEC-0006's budgets must still hold; the benchmark runs on
  the change.

## Revisit when

A protocol cannot be read or written through statements without losing something that matters; a statement
costs more than the store's budgets allow; or a case above turns out to need the wire message in the store.
