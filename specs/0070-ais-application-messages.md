# SPEC-0070: The application data of AIS messages

- **Charter job:** Navigate, Monitor
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0023, ADR-0026

## User story

As a skipper near a port or in inland waters, I want the weather, water level, warnings and traffic signals that shore stations send over AIS to be
read, so that they can be shown without a phone or a network.

## Coverage goal

AIS types 6, 8, 25 and 26 carry data for an application, named by an area code and a function number (SPEC-0023, SPEC-0058). This spec reads every
layout that the public AIVDM reference of gpsd gives, and says why for every other number that the reference or our recordings name (#230).

## What is decoded

The numbers are area/function. "6" and "8" are the addressed and the broadcast form. Types 25 and 26 have the same data, so they use the same table. All
bit positions, units and "not available" values are those of the reference, with the corrections of "Two sources" below.

**Group A: weather and water**

| Number | Type | Message | Gives |
| --- | --- | --- | --- |
| 1/11 | 8 | weather and water, older layout | position, time, wind and gust, air temperature, humidity, dew point, pressure and trend, visibility, water level and trend, currents at 3 depths, waves, swell, sea state, water temperature, precipitation, salinity, ice |
| 1/31 | 8 | the same, newer layout | the same fields in the same type |
| 1/26 | 8 | 1 to 8 sensor reports | location, name, wind, water level, currents (three kinds), sea state, salinity, weather, air gap, each with its site, time and kind of sensor |
| 1/21 | 8 | weather from a ship | both variants: the plain one, and the WMO one with the fields that are not WMO table numbers; those are given as numbers |

**Group B: notices, routes and texts**

| Number | Type | Message | Gives |
| --- | --- | --- | --- |
| 1/22, 1/23 | 8, 6 | area notice | kind of notice (128 names), start, duration, and circles, rectangles, sectors, lines, polygons and texts |
| 1/27, 1/28 | 8, 6 | route | sender, kind of route, start, duration, up to 16 positions |
| 1/29, 1/30 | 8, 6 | text for another message | text and the number that links the two |
| 1/0 | 6, 8 | text | text, sequence number (ITU-R M.1371-6, Annex 4) |
| 1/13 | 8 | fairway closed | reason, from, to, times |
| 1/19 | 8 | traffic signal | station, position, state, signal now and next |

**Group C: ports and ships**

| Number | Type | Message | Gives |
| --- | --- | --- | --- |
| 1/12, 1/25 | 6 | dangerous cargo | ports and times (1/12), cargo, amount and unit |
| 1/14, 1/32 | 6 | tidal window | up to 3 positions with times and predicted current |
| 1/15, 1/24 | 8 | more about a ship | air draught; for 1/24 also ports, state of the equipment, tonnage, fuel, persons |
| 1/16, 1/40 | 6, 8 | persons on board; 1/40 is the older number for the same data | the number |
| 1/17 | 8 | targets made by a traffic centre | up to 4: identity, position, course, speed, second |
| 1/18 | 6 | time to enter a port | time, berth, destination, position |
| 1/20 | 6 | berth | size, depth, mooring, time, services, name, position |

**Group D: inland waterways and aids**

| Number | Type | Message | Gives |
| --- | --- | --- | --- |
| 200/10 | 8 | inland ship | European number, size, type, blue cones, draught, loaded, quality of its sensors |
| 200/21, 200/22 | 6, 8 | arrival at a lock, bridge or terminal: asked, and answered | place, time, tugs and air draught, or state |
| 200/23 | 8 | weather warning | period, area, kind, values, strength, wind |
| 200/24 | 8 | water levels | country, up to 4 gauges |
| 200/40 | 8 | light signal | position, form, direction, state of up to 9 lights |
| 200/55 | 6, 8 | persons on board | crew, passengers, personnel |
| 235/10, 250/10 | 6, 8 | state of an aid to navigation | voltages, racon, light, health, inputs, off position |

## What is not

It stays as sent, with its numbers, as before.

| Number | Why |
| --- | --- |
| 1/2, 1/3, 1/4, 1/5 | questions, answers and receipts between machines (ITU-R M.1371-6, Annex 4); nothing for the crew |
| 316 and 366, functions 1, 2 and 32 | St. Lawrence Seaway and US ports: the reference names them but gives no layout |
| 366/56, 366/57 | encrypted |
| 0/29, 200/3, 211/1, 232/1, 367/33, 415/1, 669/11, and 2/6, 384/0 and 450/15 of types 25 and 26 | in the recordings; no public description in the reference. Function numbers of area 0 are for tests |
| any other | not known |

## Rules

- **The numbers are not proof.** Some senders use them for something else: the recordings have a 200/10 with 256 bits more than the message has, and two 1/16
  with hundreds. A message must have the whole of its layout. What follows it must be all zeros, as real senders do to fill a message (a 1/31 in the
  recordings has 8 of them). Otherwise it stays as sent.
- **Repeated parts** are counted from the length, not from a count in the message: one route in the recordings says 31 positions and has 3. A part that is all
  zeros at the end is padding.
- **A value outside its range is absent.** When a coordinate, a time, or a field that chooses the layout (a shape, a kind of sensor) is outside its range, the
  message is not what its numbers say, and all of it stays as sent. "Not available" is in range and gives an absent value.
- **At least, not exactly.** A highest value that means "this or more" (126 knots in 1/31) keeps that meaning: it is a value with a mark, never just the number.
- **Units** are SI. Directions are true. Times have no year, and some no month: they are given as sent, and nothing completes them. The inland messages do not say
  if their times are UTC, and the type says so.
- **Text** is cut at the first `@` and loses the spaces at its end, as in other AIS messages.
- **Reserved codes** keep their number.
- **Two sources.** The reference has mistakes (two fields with one name, a depth of 0 to 30 m in steps of 0.1 m in 5 bits, a water level in one of two units).
  Every layout is compared with a second implementation, libais. Where the two differ, the one that fits the bit width and the stated range is used, and the
  difference is listed in the documentation of the field. Where neither fits, the field is given as sent.

## Acceptance criteria

1. **Given** each number in the tables above, **then** a message built with a different value in every field gives those values, in SI.
2. **Given** each of them with every field at "not available", **then** every value is absent.
3. **Given** a field with "this or more", at that value and one below, **then** only the first has the mark.
4. **Given** a message one bit too short, one with a 1 after its end, and one with 8 zero bits after it, **then** the first two stay as sent and the third is read. For each number.
5. **Given** a coordinate, a month, a shape or a kind of sensor outside its range, **then** the whole message stays as sent.
6. **Given** a message in type 8 or 6 and the same data in types 25 and 26, **then** the result is the same.
7. **Given** the recordings, **then** a table in the test says how many of each number are read and how many stay as sent, and for a number of the tables above that stays as
   sent it says why. At least these are read: 12 of 1/11, 19 of 1/31, 2 of 1/27, 51 of 200/10, 49 of 200/55, 8 of 235/10, 3 of 1/40, and 1 each of 1/16, 1/28 and 1/30.
8. **Given** the test sentences of libais for these messages, **then** the values agree, except for the listed differences.
9. **Given** any bits with any number, **then** nothing panics (fuzz target).
10. **Given** any message, **then** its numbers and raw data are still there.

## Design

`nmea0183::ais::application` with one module for each group, and `application::read(area, function, &Bits) -> Option<Application>`. `Application` has one
variant for each message. The messages of types 6, 8, 25 and 26 get a method `content()` that calls it; their fields do not change. Reading is only
done when asked, because most users of a message want nothing of it.

The work is four pull requests, one for each group, A to D. The first brings the shared rules. The last one closes #230.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **All of the layouts, also the ones no yacht will meet.** #230 asks for each to be decoded or explained. Group A and B are what a crew sees; C and D are mostly for
   ships and rivers. Alternative: only A and B, and list the rest as not useful. Trade-off: C and D are about half of the work and of the code to keep. My
   recommendation is all four, in this order, because inland messages are the most common in the recordings; you can stop after B by saying so here. Cost if
   wrong: about two pull requests of table-driven code that few use.
2. **A message that breaks a rule stays as sent, as a whole.** Alternative: give the fields that are in range. Then a message that is something else shows a made-up
   wind. Cost if wrong: a message from a careless sender is not shown.
3. **Any number of zero bits may follow a message.** Alternative: the exact length only, which loses a real weather report of the recordings. A message of another
   kind that has the same numbers, is longer and ends in zeros would be read wrongly if all its values were in range too. Cost if wrong: one condition.
4. **Reading only.** The data goes nowhere yet: showing a notice, a water level or a wind from ashore needs a place in the store and a design (#260). A target made by a
   traffic centre (1/17) is not an AIS target of SPEC-0066 until that is decided. Alternative: decide it here, before anyone has seen real data. Cost if
   wrong: none.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5 | `ais::application::<group>::tests` | table-driven |
| 6, 10 | `ais::application::tests` | unit |
| 7 | `crates/ingest/tests/recordings.rs` | recorded data |
| 8 | `ais::application::tests::agrees_with_libais` | unit |
| 9 | `crates/ingest/fuzz/fuzz_targets/ais_decode.rs` | fuzz |

## Out of scope

- A place in the store and a way to show the data: #260.
- Sending any of these messages.

## Sources

Public references only (ADR-0026): gpsd's "AIVDM/AIVDO protocol decoding", version 1.58, for the layouts; libais 0.17 (Apache-2.0) as the second implementation and for
its test sentences; ITU-R M.1371-6 (02/2026), Annex 4, for 1/0 to 1/5. The IMO circulars (SN.1/Circ.236 and 289) that define most of them were not read.
