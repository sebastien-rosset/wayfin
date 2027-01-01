# SPEC-0304: dawn, sunrise, sunset and dusk

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0003, ADR-0014
- **Issues:** #1273. Builds on SPEC-0197 (the sun's height) and SPEC-0293 (times in requests).

## User story

As a skipper, I want to know when it gets light and dark at a place, so that I can plan an
entrance, an anchorage or a night watch.

## What this is

A query of `engine-api` (`SunTimes::sun_events`): for a position and two times, how light it is at
the first, and every sunrise, sunset and civil, nautical and astronomical dawn and dusk from the
first to the last.

- **Sunrise** and **sunset**: the sun's centre passes 0.833° below the horizon, rising or setting,
  as almanacs count it (refraction and the sun's radius, at sea level).
- **Dawn** and **dusk**: the sun's centre passes 6° (civil), 12° (nautical) or 18° (astronomical)
  below the horizon, rising or setting.
- **Day** is from sunrise to sunset; **civil**, **nautical** and **astronomical twilight** reach
  from the horizon down to 6°, 12° and 18° below; **night** is below that.

At high latitudes some events do not happen. The list then has none of them, and the light at the
first time says whether it is all day, all one twilight or all night.

The answer is calculated: it needs no data, no connection and no running engine. The operation is
in the read group of ADR-0003.

## Acceptance criteria

1. **Given** a position and two times, **then** the sunrises, sunsets and the three kinds of dawn
   and dusk from the first to the last, both included, are given in order of time, each with its
   UTC instant.
2. **Given** dates and places where the US Naval Observatory publishes these times, **then** each is
   within 2 minutes of the published one, and there are no others.
3. **Given** a span, **then** the answer says whether it is day, which twilight or night at its
   start.
4. **Given** a place and a date where the sun does not reach some of these heights, **then** there
   are no events for them, and the start says how light it is.
5. **Given** a span asked in parts, **then** the parts give the events of the whole; an event at an
   instant that two parts share is in both.
6. **Given** a span that is backwards or longer than 366 days, or a time that names no instant
   (SPEC-0293), **then** it is refused, and the refusal says why.
7. **Given** a data directory with nothing in it, **then** the query is answered, with times as
   `When` (a UTC instant, or a local time of a zone).
8. **Given** the tool, **then** `sun LATITUDE LONGITUDE [TIME] [--hours N]` lists the light at the
   start and the events from a time or now, for 24 hours unless told.

## Design

No UI. No new dependency. `geodesy` finds the crossings of a height: between the sun's highest and
lowest points its height only rises or falls, so each such part has one crossing or none, and a sun
that only just reaches a height is not missed.

## Budgets

None in `goals/budgets.toml`.

## Decisions

Ordered by cost of changing later. Merging accepts them as written.

1. **The answer is the light at the start and a list of events.** Alternative: one record a day
   with four optional times, which needs a rule for which day (of which zone) an event belongs to,
   and cannot say what an absent time means. A client that wants a day asks for that day.
2. **Every answer has all three twilights.** Alternative: the request names the ones it wants,
   which saves work and adds a choice to every call.
3. **At sea level.** The height of the eye is ignored: from 3 m up, the sun rises and sets about a
   quarter of a minute apart from these times at mid latitudes. Refraction in the actual air
   changes them more.
4. **A span is at most 366 days,** as for tide events (SPEC-0300): at most about 2,900 events.

## Tests

The published times are the US Naval Observatory's for 2027, to the minute: its `rstt/oneday`
service for the sun and civil twilight, and its yearly tables for nautical and astronomical.

## Out of scope

- A screen: #1275.
