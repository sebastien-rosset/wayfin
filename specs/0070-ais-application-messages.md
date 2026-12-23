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

The numbers are area/function. **6** is the addressed form and **8** the broadcast one. A type 25 or 26 with a number is read like a 6 when it has a destination and
like an 8 when it has none. A number in a form that its row does not have stays as sent. An asterisk marks a form that the reference does not list,
but that a recording, libais or a remark in the reference has.

**Group A: weather and water**

| Number | Form | Message | Gives |
| --- | --- | --- | --- |
| 1/11 | 8 | weather and water, older layout | position, time, wind and gust, air temperature, humidity, dew point, pressure and trend, visibility, water level and trend, currents at 3 depths, waves, swell, sea state, water temperature, precipitation, salinity, ice |
| 1/31 | 8 | the same, newer layout | the same type |
| 1/26 | 8 | 1 to 8 sensor reports (the reference says 5, but 8 fit) | location, name, wind, water level, currents (three kinds), sea state, salinity, weather, air gap, each with its site, time and kind of sensor |
| 1/21 | 8 | weather from a ship, in two variants | the values in SI; the fields that are codes of a WMO table keep their number |

**Group B: notices, routes and texts**

| Number | Form | Message | Gives |
| --- | --- | --- | --- |
| 1/22 | 8 | area notice | kind of notice (128 names), start, duration, and 1 to 10 circles, rectangles, sectors, lines, polygons and texts |
| 1/23 | 6 | area notice | the same type |
| 1/27 | 8 | route | sender, kind of route, start, duration, 1 to 16 positions |
| 1/28 | 6 | route | the same type |
| 1/29 | 8 | text for another message | text and the number that links the two |
| 1/30 | 6 | text for another message | the same type |
| 1/0 | 6, 8 | text | text, sequence number and, in types 6 and 8 only, whether a receipt is asked (ITU-R M.1371-6, Annex 4) |
| 1/13 | 8 | fairway closed | reason, from, to, times |
| 1/19 | 8 | traffic signal | station, position, state, signal now and next |

**Group C: ports and ships**

| Number | Form | Message | Gives |
| --- | --- | --- | --- |
| 1/12 | 6 | dangerous cargo, older layout | ports and times, cargo, amount and unit |
| 1/25 | 6 | dangerous cargo | amount and unit, 1 to 28 cargoes |
| 1/14 | 6 | tidal window, older layout | 1 to 3 positions with times and predicted current |
| 1/32 | 6 | tidal window | the same type |
| 1/15 | 8 | air draught | the number |
| 1/24 | 8 | more about a ship | air draught, ports, state of the equipment, tonnage, fuel, persons |
| 1/16 | 6, 8* | persons on board | the number |
| 1/40 | 6* | persons on board, an older number for it | the same type |
| 1/17 | 8 | targets made by a traffic centre | 1 to 4: identity, position, course, speed, second |
| 1/18 | 6 | time to enter a port | time, berth, destination, position |
| 1/20 | 6 | berth | size, depth, mooring, time, services, name, position |

**Group D: inland waterways and aids**

| Number | Form | Message | Gives |
| --- | --- | --- | --- |
| 200/10 | 8 | inland ship | European number, size, type, blue cones, draught, loaded, quality of its sensors |
| 200/21 | 6 | arrival at a lock, bridge or terminal, asked | place, time, tugs, air draught |
| 200/22 | 6 | the answer | place, time, state |
| 200/23 | 8 | weather warning | period, area, kind, values, strength, wind |
| 200/24 | 8 | water levels | country, 1 to 4 gauges |
| 200/40 | 8 | light signal | position, form, direction, state of up to 9 lights |
| 200/55 | 6 | persons on board | crew, passengers, personnel |
| 235/10, 250/10 | 6, 8* | state of an aid to navigation | voltages, racon, light, health, inputs, off position |

## What is not

It stays as sent, with its numbers, as before.

| Number | Why |
| --- | --- |
| 1/2, 1/3, 1/4, 1/5 | questions, answers and receipts between machines (ITU-R M.1371-6, Annex 4); nothing for the crew |
| 316 and 366, functions 1, 2 and 32 | St. Lawrence Seaway and US ports: the reference names them but gives no layout |
| 366/56, 366/57 | encrypted by the US Coast Guard, as libais says for 366/56; 366/57 has no description either |
| 0/29, 200/3, 211/1, 232/1, 367/33, 415/1, 669/11, and 2/6, 384/0 and 450/15 of types 25 and 26 | in the recordings; no public description in the reference. Function numbers of area 0 are for tests |
| any other | not known |

## Rules

**Is it this message?**

- **The numbers are not proof.** Some senders use them for something else: the recordings have a 200/10 with 256 bits more than the message has, and two 1/16
  with hundreds.
- **Length.** A message ends with its last named field. The spare bits after it may be missing, as real senders leave them out, and are not looked at. What
  follows the spare bits must be all zeros: a 1/31 in the recordings has 8 of them. Otherwise it stays as sent.
- **Repeated parts** are counted from the length, not from a count in the message: a route in the recordings says 31 positions and has 3. The whole parts that fit
  are read, at least 1 and at most the number in the table; more make the message stay as sent. A part of only zeros at the end is padding; an unknown cargo or gauge
  there is lost with it, which loses nothing. Fewer bits than a part must be zeros. The last part must be whole, its spare bits too: a missing end cannot be told from another message. A cancellation (below) needs no part, and is
  read without them when they do not fit: a missed one leaves a warning up that is over.
- **Zeros are no weather.** A station that sends the lowest pressure and the lowest water level at the same time (1/11, 1/31) sends zeros for what it does not measure:
  one in the recordings would read -60 degrees Celsius, 800 hPa and 10 m below datum. Only its position and time are given.
- **A text** has the whole characters that fit. Up to 5 bits may be left over.
- **Fields that show that it is something else:** a coordinate, a date or a time outside its range (also a day of 0 in 1/11), a shape or a kind of sensor that is reserved, an
  MMSI of more than 9 digits or an IMO number of more than 7 (1/17), a light signal of more than 9 digits (200/40). Then all of it stays as sent.

**Values**

- **"Not available" is absent.** A measured value outside its range is absent too. A reserved code of a list keeps its number.
- **At least, at most.** A lowest or highest value that means "this or less" or "this or more" is a value with that mark (126 knots or more, 799 hPa or less).
  So is a visibility whose flag says that the instrument could not see further.
- **Units** are SI, temperatures in kelvin. Directions are true, except the wind relative to the bow in 1/21, which has a name of its own, and the orientation of a
  light signal (200/40), which the reference does not explain and is given as an angle of unknown reference.
- **Times** are given as sent, and nothing completes them: only 200/23 has a year. The inland messages do not say if they are in UTC, and the type says so. In 1/11 the
  time is absent only when day, hour and minute all are; a day of 31 with an hour is the 31st.
- **An amount of cargo** (1/12, 1/25) without a unit is absent. What a cargo is (1/25) is a number as sent, because its meaning depends on the rules it is carried under.
- **A duration of 0 cancels** in 1/22, 1/23, 1/26, 1/27 and 1/28, and so does notice 126 or route type 31. It is a cancellation in the type, never a length of 0.
- **Lines and polygons** of a notice start at the shape before them: a point, or another line or polygon that goes on. Without one, the message stays as sent. The points are given as
  sent (direction and distance), with the start.
- **Text** is cut at the first `@` and loses the spaces at its end.

**Corrections of the reference.** Each layout was or will be compared with libais, which reads most of them. Where they differ, the one that fits the bits and the stated
range is used. **Where both fit, or neither, the field is given as sent and named so.** Known now:

| Field | Problem | Read as |
| --- | --- | --- |
| 200/24 water level | the reference has a signed number, libais a sign bit and a size; +727 cm in one is -727 cm in the other | as sent: the 14 bits, with no sign and no unit |
| 200/23 lowest and highest value | a sign bit and a size, not said which sign it means, nor what is measured | as sent; absent when the size is 255, "unknown" with either sign |
| 1/31 temperatures and dew point | all bits set is "not available" for senders that follow 1/11, one of them in the recordings, and -0.1 degrees by the layout | absent |
| 1/31 humidity, directions, visibility | the same senders use the values of 1/11 | absent: outside the range |
| 1/21 longitude (WMO) | "not available" is 65536, which 16 bits cannot hold | 65535 is absent |
| 1/13 radius | "not available" is 10001, which 10 bits cannot hold | above 1000 is absent |
| 1/31 swell period | "not available" is 360, which 6 bits cannot hold | above 60 is absent |
| 1/24 fuel | 16382 is both "or more" and "not available" | 16382 is "or more", 16383 absent |
| 1/21 pressure (WMO) | no "not available" value | above 2000 is absent |
| 1/17 speed | 10 bits, but only 8 are left | 8 bits |
| positions | "not available" is 181000 and 91000, which are good places 3 and 1.5 degrees from zero | 181 and 91 degrees are absent |
| salinity, all messages | per cent, up to 50; the sea has 3.5 | per mille |
| 1/21, 1/26, 1/31 pressure | "add 400", or 0 is "800 or less" while 1 is 800 | 1 is 800 hPa, 0 is 799 or less, 402 is 1201 or more |
| 1/11, 1/31 depth of a current | steps of 0.1 m, but 5 bits for 0 to 30 m | whole metres |
| 1/21 course (WMO) | steps of 1 degree, but 7 bits for 0 to 359 | steps of 5 degrees, as the heading and as libais |
| 1/26 swell height | steps of 0.1 m, then "value * 0.5"; "or more" is 24.6 m at 246 | steps of 0.1 m |
| 1/26 conductivity | steps of 0.1 S/m, but 701 is 7.01 | steps of 0.01 S/m |
| 1/24 power | "1 hp", with no word on which horsepower | the number, in horsepower |
| 200/10 draught | 1 to 200 in steps of 0.01 m, which is 2 m at most; libais has steps of 0.1 m | 1 to 2000 in steps of 0.01 m: the recordings have 1.6 m and 3.2 m |
| 1/21 pressure change (WMO) | 0 to 100, for -50 to 50 hPa in steps of 0.1 | 0 to 1000 |
| 1/21 past weather (WMO) | table 020005 for the first and 020004 for the second; the names of the tables are the other way round | the numbers as sent, in the order of the message |
| 1/26 forecast water level | steps of 0.001 m, with the range of steps of 0.01 m | steps of 0.01 m |
| 1/27 latitude | steps of 0.001 minutes, in the 27 bits that 1/28 has for 0.0001 | steps of 0.0001 minutes |
| 200/40 orientation | 0 to 39 degrees in 9 bits | 0 to 359 degrees |
| 200/21, 200/22 time | libais reads it one bit later, and the air draught in steps of 0.1 m | as the reference: its fields follow each other and end at the length |

## Acceptance criteria

1. **Given** each number and form in the tables above, **then** a message built with a different value in every field gives those values, in SI. The same number in the other
   form stays as sent.
2. **Given** each of them with every field that has a "not available" value at that value, **then** those are absent, and the other fields have their value.
3. **Given** a field with an "or more" or "or less" value, at that value and next to it, **then** only the first has the mark. **Given** a visibility with its flag, **then** it has it.
4. **Given** each fixed layout one bit short of its last named field, and with a 1 after its spare bits, **then** it stays as sent. **Given** it without its spare bits, and with 8 zeros after
   them, **then** it is read.
5. **Given** each layout with repeated parts, **then** 1 and the most parts are read, 0 and one more than the most stay as sent, a part cut short that contains a 1 makes it stay as sent, and a
   wrong count in the message changes nothing.
6. **Given** a coordinate, a month, a shape or a kind of sensor outside its range, or a line with nothing before it, **then** the whole message stays as sent.
7. **Given** each row of the table of corrections, **then** a test has the value it is about. **Given** a 1/11 and a 1/31 of zeros, **then** they have only a position and a time. A 1/11 with day 31, hour 5 has a time.
8. **Given** the same data in a type 6 and an addressed type 25 and 26, or in a type 8 and a broadcast one, **then** the result is the same, also for data longer than a real type 25 has. For
   1/0 the layouts differ by the receipt bit, and each has a test.
9. **Given** a cancellation of each kind, also one with no part, **then** the type says so.
10. **Given** the recordings, **then** a table in the test says how many of each number are read and how many stay as sent, and why. Read: 10 of 1/11, 19 of 1/31, 2 of 1/27, 51 of
    200/10, 49 of 200/55, 7 of 235/10, 3 of 1/40, and 1 each of 1/16, 1/28 and 1/30. As sent: 1/12, 1/14, 1/18 and 1/32, all too short, and the 200/10 and two 1/16 above.
11. **Given** any bits with any number and form, **then** nothing panics (fuzz target).
12. **Given** any message, **then** its numbers and raw data are still there.

## Design

`nmea0183::ais::application` with one module for each group, and `application::read(form, area, function, &Bits) -> Option<Application>`, where the form is
addressed or broadcast, and whether it is a type 25 or 26. `Application` has one
variant for each message. The messages of types 6, 8, 25 and 26 get a method `content()` that calls it; their fields do not change. Reading is only
done when asked, because most users of a message want nothing of it.

The groups are written in the order A to D. The first brings the shared rules.

## Budgets

None. The mutation and coverage floors of `ingest` apply.

## Decisions

Ordered by cost of changing later. If the maintainer does not answer, merging accepts them.

1. **All of the layouts, also the ones no yacht will meet.** #230 asks for each to be decoded or explained. Group A and B are what a crew sees; C and D are mostly for
   ships and rivers. Alternative: only A and B, and list the rest as not useful. Trade-off: C and D are about half of the work and of the code to keep. My
   recommendation is all four, in this order, because inland messages are the most common in the recordings; you can stop after B by saying so here. Cost if
   wrong: about half of the table-driven code that few use.
2. **A message that breaks a rule stays as sent, as a whole.** Alternative: give the fields that are in range. Then a message that is something else shows a made-up
   wind. Recommendation: all or nothing. Cost if wrong: a message from a careless sender is not shown.
3. **Water levels and warning values of the inland messages stay as sent, without a sign** (200/24, 200/23). Alternative: the reference's reading, which is probably right, because a
   river seldom stands 7 m below its gauge. A wrong sign makes shallow water look deep, so I recommend to wait for the text of the inland standard or a reading that can be
   compared with a gauge. Cost if wrong: a river boat sees no water level yet.
4. **Zeros may follow a message, and its spare bits may be missing.** Alternative: the exact length only, which loses a real weather report and a real 1/16 of the recordings. The risk is
   another message with the same numbers that is longer, ends in zeros and has all its values in range. Recommendation: as written. Cost if wrong: one condition.
5. **-0.1 degrees is read as "not available" in a 1/31.** Alternative: believe it, and show -0.1 degrees for a station that has no thermometer, as one in the recordings does. A true
   -0.1 is lost. Recommendation: as written. Cost if wrong: one condition.
6. **Forms that the reference does not list** (asterisks). The reference asks for them for 1/16 and 235/10; 1/40 is in the recordings and libais. Inland arrivals and persons as a broadcast
   are only in libais, which puts the fields elsewhere, so they stay as sent. Alternative: only the listed forms. Cost if wrong: one table.
7. **Reading only.** Showing a notice, a water level or a wind from ashore needs a place in the store and a design (#260). A target made by a traffic centre (1/17) is not an AIS target of
   SPEC-0066 until that is decided. Alternative: decide it here, before anyone has seen real data. Recommendation: read first. Cost if wrong: the types change once when they are first used.

8. **The lowest pressure with the lowest water level is no weather.** Alternative: believe the message, and show -60 degrees and a low tide of 10 m. A real station that measures both of these
   lowest values at once does not exist. Recommendation: as written. Cost if wrong: one condition.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 7, 9 | `ais::application::<group>::tests` | table-driven |
| 8, 12 | `ais::application::tests` | unit |
| 10 | `crates/ingest/tests/recordings.rs` | recorded data |
| 11 | `crates/ingest/fuzz/fuzz_targets/ais_decode.rs` | fuzz |

Test messages are built by the tests or come from the recordings. None is copied from another project's tests (ADR-0026).

## Out of scope

- A place in the store and a way to show the data: #260.
- Sending any of these messages.

## Sources

Public references only (ADR-0026): gpsd's "AIVDM/AIVDO protocol decoding", version 1.58, for the layouts; libais 0.17 (Apache-2.0) to compare them; ITU-R M.1371-6 (02/2026), Annex 4, for 1/0 to 1/5. The IMO circulars (SN.1/Circ.236 and 289) that define most of them were not read.
