# ADR-0042: Every routing decision is a setting, and one that is off costs nothing

- **Date:** 2026-12-29
- **Decider:** product owner
- **Amends:** ADR-0020, ADR-0021 (the traffic rules no longer apply unconditionally).

## Context

The router makes more and more decisions for the skipper: what to keep off, what to prefer, which
rules to follow. Some are expensive: following traffic separation schemes made one NOAA test
route take about twice as long to find. Some skippers, waters or uses do not want a given one. Until
now the profile holds most margins, but some decisions are built into the engine, and nothing says
that switching one off saves its cost.

## Options

1. **Built in where the right answer seems clear.** Fewest settings. A skipper who disagrees has no
   way out, and everyone pays for every feature.
2. **Settings that change the result only.** An off switch changes the route, but the data is still
   read and computed. Simple to write, and the cost of every feature adds up.
3. **Settings that decide what runs.** An off switch also skips the work. Each feature needs its own
   path to skip and a test of it, and stored or reused data must say which settings built it.

## Decision

Option 3.

1. **Configurable.** Every routing decision is set by a routing profile, a boat profile or an input
   of the route calculation. A new decision arrives with its setting, a default and its units.
   Numbers that only tune how the search finds the answer, such as cell sizes or heuristic weights,
   are not decisions and need no setting; the accuracy and time limits of ADR-0020 govern them.
2. **Off means not run.** When a setting switches something off, no code that only serves it runs:
   neither in the search, the route check, nor the building of routing data. A spec that adds such a
   setting has an acceptance criterion for this, tested by observing that the work is not done, not
   only that the result is the same.
3. **Defaults are safe.** A switch that protects the boat or follows a rule of the road is on by
   default, and a profile that turns it off is listed as less safe than Standard.
4. **Traffic rules** (COLREGs Rules 9 and 10) get such a switch. On, ADR-0020 applies. Off, the
   router and the check of a route say nothing about lanes, separation zones or channel sides, and
   the skipper answers for them.

The route check's findings that keep the boat off the ground or from hitting something cannot be
switched off; their margins are settings, as now.

## Consequences

- Specs for new routing features name the setting and what is skipped when it is off.
- Routing data that is kept between calculations is keyed by the settings that shaped it.
- Settings multiply the combinations to test. Each is tested on its own, on and off.
- Existing built-in decisions are brought under this record as their code is next changed. The
  traffic rules come first.

## Revisit when

A setting cannot skip its work without duplicating a large part of the router, or the number of
settings makes profiles hard to understand.
