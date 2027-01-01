# SPEC-0274: Complex line styles in a chart picture

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0011, ADR-0014, ADR-0052
- **Issues:** part of #1192 (part of #712)

## User story

As a developer of the chart display, I want the picture of a cell (SPEC-0270) to draw the named
line styles that the rules ask for, so that limits of anchorages, cable areas, caution areas and
recommended tracks are told apart.

## What this is

A line style of the catalogue is an XML file: a pen, the dashes it draws and the symbols it places
in each interval, all in millimetres. It is read from the catalogue directory as it is asked for.
The pattern runs along the edges of a feature that are drawn (SPEC-0272), joined where one edge
goes on from the last, and each symbol turns with the line.

Composite line styles are not drawn: no rule for a feature of the chart names one.

## Acceptance criteria

1. **Given** any line style of the catalogue that is not composite, **then** its interval, pen,
   dashes and symbols are read;
   a dash of a negative length runs back from its start.
2. **Given** any text as a line style, **then** reading it does not panic.
3. **Given** a line, **then** each dash is drawn where it lies in every interval, around corners,
   and a dash that runs past the end of the line is cut there.
4. **Given** a symbol of a line style, **then** it is drawn at its position in every interval that
   reaches it, turned with the line, and not where the line has ended.
5. **Given** edges that follow one another, **then** the pattern goes on across them; a masked edge
   or one on the limit of the data is not drawn.
6. **Given** a line style that the catalogue does not have, one named as a path, or one that is
   composite, **then** nothing is read from elsewhere, and the instruction is counted as left out.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Text and area patterns: #1192.
