# SPEC-0351: Texts of a compiled cell drawn with its tiles

- **Charter job:** Navigate
- **Owner:** product owner
- **Decision records:** ADR-0006, ADR-0012, ADR-0053
- **Issues:** #1341

## User story

As a navigator, I want the names and light descriptions on a chart that moves with my hand, so
that I can tell what I am looking at while I pan and zoom.

## What this is

The third part of drawing from tiles (SPEC-0323, SPEC-0350): the texts that the portrayal rules
give the features of one cell. Each text that differs is set once, in the committed font, and
stamped at its places as a symbol is.

## Acceptance criteria

1. **Given** a compiled cell and the catalogue, **then** each text is at the position the rules
   give, or else at its feature, with its size, colour, face, alignment, offset and turn.
2. **Given** another view or other colours, **then** a text keeps its size in pixels and its place,
   takes the colours, and no geometry is put on the device again.
3. **Given** a text and a symbol of one display priority, **then** the text lies over the symbol.

## Out of scope

- The text at the end of a light sector's leg, and texts that give way to one another: #1368.
