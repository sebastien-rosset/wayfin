# SPEC-0294: Italic and light text in chart pictures

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0053
- **Issues:** part of #1248

## User story

As a navigator, I want the lettering of a chart picture to differ where the chart's rules say it
differs, so that a name of one kind does not read as another.

## What this is

The portrayal rules of catalogue 2.0.0 ask for two faces beyond the regular one: `FontSlant:Italics`
and `FontWeight:Light`. SPEC-0289 drew every text upright and regular. The drawing data now says
the face of each text, and `chart-render` draws it from Noto Sans Italic or Light, committed with
the regular face.

## Acceptance criteria

1. **Given** `FontSlant:Italics` or `FontWeight:Light`, **then** the texts that follow have that face
   until the rules set another; italic wins where both are set.
2. **Given** a text of each face, **then** `chart-render` draws it with the committed font of that
   face, on a machine with no fonts too.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Bold and underlined text, which the rules of catalogue 2.0.0 do not ask for.
- Rotated text, which only a `TextPlacement` asks for, and scripts that Noto Sans does not have:
  #1248.
