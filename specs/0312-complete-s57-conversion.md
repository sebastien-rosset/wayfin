# SPEC-0312: The rest of the S-57 to S-101 conversion

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0011, ADR-0030
- **Issues:** #1296 (part of #712)

## User story

As a skipper or racer, I want an S-57 chart converted to S-101 as fully as the IHO guidance
describes, so that it is drawn and queried like the S-101 chart that will replace it.

## What this is

SPEC-0202 converts classes and attributes one record at a time. S-65 Annex B (edition 2.0.1) also has
a converter build things that no one record holds, and read standard phrases in `INFORM`. This adds
them. Clause numbers are the guidance's.

No record is dropped and what a record wrote is kept, so the marks, lights and safety checks, which
read what was written, do not change. Features may be **added** (a bridge over its span, an AIS aid),
and a record may be left **uncharted** where another now charts it.

- **Named phrases** (2.3): a part of `INFORM` that reads as one of the guidance's phrases gives the
  feature type or attribute that the guidance says. Types: island group (4.7.1), discoloured water
  (6.5), in dispute (11.2), collision regulations limit (11.13.5, drawn along the boundary of its
  area), marine pollution regulations area (11.16), vessel traffic service area (12.13), pilotage
  district (13.1.2). Attributes: waterway distance (4.4), boathouse (4.8.15), wave energy device,
  underwater turbine and submarine volcano (6.2.2), speed limit (9.1.2), activation of fog signals
  (12.5) and lights (12.8.5.6), height of a light (12.8.1), rescue coordination centre (13.2).
- **Physical AIS aid** (12.14.1): a feature whose note says it transmits gets a physical AIS aid at
  its position, as its equipment.
- **Collections** (4.8.10, 9.2.5, 10, 15): a `C_AGGR` becomes the system that its members make:
  traffic separation scheme, deep-water route, two-way route, archipelagic sea lane, fairway system,
  range system, mooring trot or bridge, with the S-101 association to each member. A `C_ASSO` does so
  only for fairways and lights; the guidance converts no other.
- **Bridges** (4.8.10): a span that no collection puts in a bridge gets a bridge over it, with the
  span's names and general attributes, and `BridgeAggregation` between them.
- **Sector lights** (12.8.6.1): the sectored `LIGHTS` records of one position and structure are one
  `LightSectored` with all their sectors. The other records stay, uncharted, and what led to them leads
  to it. Records that differ in anything but their sectors (scale, dates, height, category, notes)
  stay apart.
- **Radar wavelength:** `RADWAL` becomes `radarWaveLength`.
- **Older S-101 names** are read as the current ones when the cell is read, not when it is drawn.

## Acceptance criteria

1. **Given** each phrase above on a class the guidance names for it, **then** the feature has that
   type or attribute.
2. **Given** a navigation aid noted as transmitting AIS, **then** a physical AIS aid stands on it, shown at
   the same scales and on the same days.
3. **Given** a collection of each kind above, **then** it is that system, linked to its members by the
   named association; any other collection is left as it was.
4. **Given** a span with clearances, **then** there is a bridge over it that has its name and no
   clearance, and the span keeps its clearances.
5. **Given** two or more sectored lights at one position on one structure that differ only in
   their sectors, **then** one feature has every sector, the others are not charted, each keeps
   what it wrote, and what led to them leads to it.
6. **Given** a radar transponder with `RADWAL`, **then** it has the band and length of each.
7. **Given** an S-101 feature under an older name, **then** it is read under the current one.
8. **Given** any bytes, **then** the reader does not panic, what it adds is bounded by the input, and its time
   and memory grow in step with it.

## Budgets

None of `goals/budgets.toml` applies.

## Decisions

1. **One S-57 record is no longer one feature.** Replaces decision 4 of SPEC-0202. Alternative: keep
   it, and leave bridges and sector lights unlike S-101. Added features have no safety values.
2. **Named systems have no geometry.** S-101 allows it; the guidance lets a converter make a surface
   or curve from the members, which is invented geometry. Cost: a system's name is not drawn.
3. **An area in dispute overlaps the administration area** that covers it, which is not cut. The
   guidance partitions it. Cost if wrong: a pick there answers with both.

## Out of scope

- What the guidance leaves to the data producer to encode by hand.
- `SOUACC` as a spatial quality record: SPEC-0211, decision 2.
