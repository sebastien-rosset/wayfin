# SPEC-0209: Passing under a bridge by its spans

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0020
- **Issues:** #818

## User story

As a skipper whose boat fits under a span of a charted bridge, I want the route check and the router
to take the span's clearance, not to refuse the whole bridge as of unknown height.

## What this is

S-101 charts a bridge as a `Bridge` feature that aggregates `SpanFixed` and `SpanOpening` features
(SPEC-0202 links them). The clearances are the spans'. A `Bridge` that charts no clearance of its own
is, where its spans cover it, judged by the spans alone.

**Covered** means: all of the bridge that comes within half the beam and the margin of position of the
leg lies within a span of that bridge. "Comes within" is taken with square ends to the leg. A span
covers a bridge drawn as an area only by its own area, and a bridge drawn as a line by its area or
by running along the line within 1 m. A gap between spans of up to 5 cm along the course of the leg counts as closed.

A bridge's spans are the features of its cell named `SpanFixed` or `SpanOpening` that it links to, or
that link to it.

## Acceptance criteria

1. **Given** a bridge without a clearance, covered where the leg passes by a span that the boat passes
   under, **then** nothing blocks, and the span's clearance is told.
2. **Given** the same leg passing under a part of the bridge that no span covers, wholly or across
   some of the beam, **then** the bridge blocks as of unknown clearance.
3. **Given** a covering span that is too low or of unknown clearance, **then** the span blocks.
4. **Given** a feature over the water that is not a span of this bridge, **then** it covers nothing of
   the bridge.
5. **Given** a bridge that charts a clearance, or one that cannot be read, **then** it is judged by it
   whatever its spans say.
6. **Given** a bridge and spans charted as lines, **then** the same holds.
7. **Given** the router, **then** what it bars of a bridge is what the check blocks of it.
8. **Given** a bridge and spans too intricate to judge (more than 128 sides near the leg, or 1024
   across it, or more than 64 spans), **then** the bridge blocks.

## Budgets

None in `goals/budgets.toml`.

## Decisions

1. **A span covers only what it is drawn over.** A part of the bridge without a span, such as a pier
   or a side arm, keeps blocking. Alternative: ignore the bridge once it has any span, which risks a
   mast.
2. **The margin of position applies.** The boat must be inside the span by the margin, so a span
   narrower than the beam and twice the margin never covers. A coarse chart can so refuse a passage
   that is there. Alternative: the beam alone, which trusts the chart's positions. Recommended as
   written; if wrong, routes are refused, not risked.
3. **Coverage is exact, with 5 cm for joins along the course.** Charted positions are about a centimetre apart at the
   finest, so 5 cm closes only rounding. Alternative: 1 m, which hides a pier. If wrong, a span that
   does not quite meet its neighbour keeps the bridge shut.
4. **What is too intricate blocks.** 128 sides near a leg and 1024 across it are far above any
   bridge in the test data, and keep the work of one leg to a few million steps. Alternative: no
   limit, which lets one chart stall the router. If wrong, such a bridge is refused.

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 6, 8 | `route::check::tests` | unit |
| 7 | `route::router::water::tests` | unit |
