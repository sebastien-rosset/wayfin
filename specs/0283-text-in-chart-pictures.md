# SPEC-0283: Text in chart pictures

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0053
- **Issues:** part of #1192

## User story

As a navigator, I want the names, light descriptions and other text of a chart in its picture, so
that I can tell one mark from another.

## What this is

The rules of the portrayal catalogue ask for text with `TextInstruction`, placed at a feature, with
a size in points, a colour, an alignment and an offset in millimetres (S-100 Part 9a). The drawing
data of a picture holds each text with its place in pixels. `chart-render` draws it with glyphon
from Noto Sans, which is committed with its licence; the fonts of the machine are never used.

## Acceptance criteria

1. **Given** a text instruction, **then** the picture holds the text, with `&s`, `&c`, `&m` and
   `&a` read as `;`, `:`, `,` and `&`, at the point of the feature, the middle of its line or a
   place inside its area.
2. **Given** an offset or a vertical offset, **then** the text moves by it, right and up.
3. **Given** a ray before the text, **then** the text is placed at the end of the ray.
4. **Given** a size, a colour and an alignment, **then** the text has them; without them it is 10
   points, black, starting at its place and standing on it. A point is 96/72 pixels.
5. **Given** a text of no characters, or a colour the palette does not have, **then** nothing is
   drawn for it and it is counted as left out. A text of more than 256 characters is cut there.
6. **Given** text, **then** it lies over the fills, lines and symbols of its priority, and a hidden
   layer takes its text with it. No text is left out for overlapping another.
7. **Given** drawing data with text, **then** `chart-render` draws it in its colour, on the side of
   its place that its alignment says, over what came before and under what comes after.
8. **Given** a machine with no fonts, **then** the text is drawn all the same.
9. **Given** any text, size or place, numbers that are not finite among them, **then** nothing
   panics.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Bold, slanted and underlined faces: every text is upright and regular.
- Rotated text: text is upright.
- Scripts that Noto Sans does not have, such as Chinese.
- Area patterns: #1192.
