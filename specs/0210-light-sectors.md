# SPEC-0210: The sectors of a light

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0014
- **Issues:** #819

## User story

As a navigator closing a coast at night, I want every charted sector of a light with its colour and
bearings, not only the first.

## What this is

The marks of SPEC-0191 answer with a list of sectors, in the place of the two bearings of one
sector. An S-101 `LightSectored` states several groups of characteristics, each with several sectors.
An S-57 light is charted as one object for each sector.

A sector has its two bearings, colours, visibility, nominal range and orientation, and the rhythm,
group and period of the group of characteristics it is in. Each is absent, unknown or given. The
other marks are unchanged: of an S-101 light with sectors they tell of the first.

## Acceptance criteria

1. **Given** an S-101 light with several groups of characteristics, each with several sectors,
   **then** every sector is told, in the order written, each with its own values and its group's
   rhythm, group and period.
2. **Given** an S-57 light that writes a bearing of a sector, **then** it has that one sector; a light
   that writes none has no sectors.
3. **Given** a value of a sector that is empty or unreadable, **then** it is unknown, and the other
   sectors are told as they are.
4. **Given** a sector with no bearings, such as a directional one, **then** it is still told.

## Budgets

None in `goals/budgets.toml`.

## Decisions

1. **Sectors are a list beside the other marks.** Alternative: every light as a list of sectors, an
   all-round light being one, which is one shape for a client but moves colour, range and rhythm of
   every mark. Recommended as written; if wrong, the other shape is an API change (allowed at this
   stage).

## Tests

| Criterion | Test | Kind |
| --- | --- | --- |
| 1 to 4 | `chart::query::tests` | unit |
