# SPEC-0298: Italic and light text in chart pictures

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
3. **Given** a text that the rules rotate, **then** it is drawn upright and counted as
   `TextRotation`.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Bold and underlined text, which the rules of catalogue 2.0.0 do not ask for.
- Drawing rotated text, which only a `TextPlacement` of a native S-101 cell asks for (no test
  cell does, and the text renderer cannot turn a line), and scripts that Noto Sans does not have,
  whose fonts are tens of megabytes: #1248.
