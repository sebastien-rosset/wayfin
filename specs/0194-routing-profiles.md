# SPEC-0194: Routing profiles, the base

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014, ADR-0017, ADR-0020, ADR-0021, ADR-0029, ADR-0030
- **Issues:** Part of #397 (a saved route names a profile). Builds on SPEC-0193.

## User story

As a skipper or racer, I want to write down once how much room my boat is to keep, under a name such
as "Cruise" or "Inshore", so that a route is checked with those margins and I do not give them again
each time.

## What this is

The first part of ADR-0021: the settings of a routing profile, a shipped **Standard** profile, the
user's own profiles as documents, and the route check of SPEC-0193 taking its margins from one of
them. A profile holds only settings that the engine acts on. Each later setting is added together
with the code that reads it, so that nothing a skipper writes is silently ignored.

## Settings

Each is declared once, with its unit, limits, value in Standard, the direction that is safer
(ADR-0017) and a description. A new setting is one declaration and one field. A profile that does not
state a setting takes the value of Standard, so profiles written before the setting stay good.

All are in SI units. For all but `lane_angle` larger is safer and the least value is the floor; for
`lane_angle` smaller is safer and the greatest value is the floor:

| Name | What it keeps | Limits | Standard |
| --- | --- | --- | --- |
| `under_keel` | under the keel | 0.1 to 50 | 0.5 |
| `overhead` | above the mast | 0.1 to 50 | 1 |
| `land` | from land and coastline | 1 to 3,704 | 50 |
| `dangers` | from shoals, dangers and unsurveyed water | 1 to 3,704 | 50 |
| `lit_marks` | from marks with a light | 1 to 3,704 | 20 |
| `unlit_marks` | from marks without one | 1 to 3,704 | 30 |
| `structures` | from structures in the water | 1 to 3,704 | 20 |
| `zone_margin` | the margin of position of zones of confidence C, D and U (ADR-0020), in metres | 50 to 500 | 500 |
| `lane_angle` | how far off a traffic lane's direction, or off square to it, a course is not noted, in radians | 0.0873 (5°) to 0.785 (45°) | 0.524 (30°) |

`zone_margin` is added to the clearances where a cell states zone C, D or U, or none, and a feature
states no accuracy of its own; the margin of depth is not changed. It widens what is looked at under
the hull too: with a smaller margin, a low bridge or cable, an area that may not be entered or a
lane taken the wrong way in such a cell is found only nearer to the leg. `lane_angle` only says which
courses through a lane are not noted: a course within 30° of the reverse of the lane's direction is
against it and blocks, whatever the angle (SPEC-0193).

One setting has no value in Standard: `cable_margin`, in metres, 0.1 to 50. A document that states
it has a cable with no safe clearance passed under on its charted one, keeping that far below it
(ADR-0020, SPEC-0193). Unstated, such a cable is in the way. A stated one is less safe than Standard.
The night keeps the day's: the night table does not take it.

The limits are those that SPEC-0193 gives the check. A mark without a light is kept at the larger
of `lit_marks` and `unlit_marks` (SPEC-0193).

The boat's draft, air draft and beam are not settings of a profile (ADR-0018). The client gives them
with the request, all three, or gives no boat, and then they are the settings `design.draft`,
`design.air_height` (Signal K's `design.airHeight`) and `design.beam` of the data directory, as saved
when the request is made. `design.length` is defined beside them; no check uses it yet.

## Documents

A user's profile is `routing-profiles/<id>.toml` in the data directory (ADR-0029), the id being 1 to
64 letters, digits, `-` and `_`:

```toml
schema = 1
name = "Cruise"
under_keel = 1.0
land = 200.0
```

`name` is 1 to 64 characters and is needed. `standard` is the id of the shipped profile: a file of
that name is refused, since a template is not edited in place. A document with an unknown field, a
value outside its limits or any other fault is refused as a whole; the check never falls back to
Standard or to a part of the document. The documents are read when they are asked for, so a change
takes effect at the next check. A list reads at most 64 documents and says so of each one more; a
check reads the one document it names. The committed JSON Schema is
`docs/routing-profile.schema.json`.

## Through `engine-api`

- A client lists the profiles: Standard first, then the documents in the order of their ids, each
  with its settings or everything that is wrong with it.
- A client checks a route with the boat (draft, air draft, beam), or none for the one of the
  settings, and a profile id, or none, which
  means Standard. The answer holds the check of SPEC-0193 and the profile used: its id, name, every
  setting of it, and the names of the settings that are **less safe than Standard** (ADR-0021).

## Acceptance criteria

1. **Given** the declarations, **then** each has a description, a Standard value within its limits
   and a least value above zero, and Standard has exactly those values.
2. **Given** a document that states some settings, **then** they are used and the others are those of
   Standard; values at the limits are taken.
3. **Given** a document with a value outside its limits, an unknown field, no name, a wrong version,
   or text that is not TOML, **then** it is refused and each fault is named. No bytes make the reader
   panic.
4. **Given** a profile, **then** the settings less safe than Standard are named, and only those.
5. **Given** a boat and a profile, **then** the limits of the route check are those of both.
6. **Given** the fields of a profile document, **then** the committed schema is what they generate.
7. **Given** a data directory with good, broken and too many documents and a `standard.toml`,
   **when** a client lists the profiles, **then** they are as under "Documents" and "Through
   `engine-api`".
8. **Given** a compiled store, **when** a client checks a route with a profile id, with none and with
   one that changed since the last check, **then** the findings and the profile in the answer are
   those of that document, or of Standard.
9. **Given** a profile id that is not one, names no document or names a refused one, **then** the check
   is refused and says why.
10. **Given** a zone margin and a lane angle, **then** the check uses them: a smaller margin narrows
    only zones worse than B, and the angle never changes what is against a lane. Unless stated they
    are 500 m and 30°.
11. **Given** a document, **then** there is no cable margin unless it states one, which is then used by
    day and by night and named as less safe than Standard; one outside its limits or in the night
    table is refused.
12. **Given** a check or a route request with no boat, **then** the `design.*` settings are the boat,
    the same answer as giving those values. With one of draft, air height or beam unset or outside its
    limits, the request is refused and names it.

## Design

No UI. No new external dependency. `route::profile` declares the settings and reads a document
(pure); `engine` reads the files. `engine-api` has the records.

## Budgets

None of `goals/budgets.toml` changes.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **Only settings with a reader are in a profile.** ADR-0021 also lists wind and wave limits, the
   no-go angle, preferences, sail use and accuracy. Nothing reads them yet, and a skipper who writes
   a wind limit that no router obeys would be misled. Alternative: declare them all now. Each one
   not there yet is tracked in the issues under "Out of scope". Cost if wrong: a profile written
   today holds less, and gains settings later without change.
2. **The values of Standard** are chosen here, as ADR-0021 leaves them to be set with sailors before
   beta 1: 0.5 m under the keel, 1 m overhead, 50 m from land and dangers, 20 m from lit marks and
   structures, 30 m from unlit marks. Wider values close common passes (a marked channel 100 m wide
   already has no room for 50 m from its marks); narrower ones leave little room for the error of a
   chart and a GPS fix, though the zone of confidence is added on top. Cost if wrong: a number.
3. **A boat is given whole or not at all.** A request gives all three dimensions or none, and then the
   settings are the boat. A draft from the request with a beam from the settings would be nobody's
   boat. A setting with no value, or one that cannot be read, refuses the check: there is no dimension
   that is safe to assume. Cost if wrong: an optional field each.
4. **A broken profile refuses the check.** ADR-0029 keeps the last good value of a setting; here
   nothing is held between checks, and another profile's margins in place of the one asked for would
   be wrong without the skipper seeing it.
5. **A check takes its margins from a profile only.** A client that wants other margins writes a
   profile; creating one through `engine-api` is #772. Alternative: overrides with each check, which
   ADR-0018 has for a routing problem and which can be added when the router needs them. Cost: until
   then a client with no access to the data directory has Standard and the profiles already there.
6. **Numbers chosen here:** ids and names of 1 to 64 characters and 64 documents in a list, as for
   connections. The limits of the settings are those of SPEC-0193.
7. **The zone margin may go down to 50 m, that of zone B** (ADR-0020), for a skipper who knows a
   place. Alternative: keep 500 m fixed. Cost if wrong: a poorly surveyed danger that lies nearer
   than charted is not found; the note of low quality still says the data is poor.
8. **The lane angle is in radians**, as every value is SI, and a screen converts it. One angle serves
   both following and crossing, as the check had it. It is 5° to 45°: under 5° a course along a lane
   is noted for the ordinary wander of a heading, and at 45° following and crossing cover all but
   courses 135° to 150° off the lane's direction, so more would say nothing.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1 to 5 | `route::profile::tests` | unit, property |
| 10 | `route::profile::tests`, `route::check::tests` | unit |
| 11 | `route::profile::tests` | unit |
| 6 | `engine::config::tests` | unit |
| 7, 8, 9, 12 | `crates/engine/tests/charts/profiles.rs` | integration |

## Out of scope

Each is an issue labelled `deferred`: more templates and the user's choice of a default profile
(#771); creating and saving profiles through `engine-api`, with immutable versions
(#772); margins at night (SPEC-0197, #773) and for reduced visibility, heavy weather and
short-handed (#777); A saved route naming its profile:
#397. Weather limits, preferences, motoring and sail use come with the routers that read them
(#711). Course-mark and traffic-scheme clearances come with race courses and the router (#711).
