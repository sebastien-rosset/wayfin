# SPEC-0277: Current arrows in a chart picture

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0019, ADR-0052
- **Issues:** part of #712

## User story

As a developer of the chart display, I want the picture of a chart (SPEC-0270) to show the stream at
a time I choose, so that a passage can be planned against it.

## What this is

The request may name a time and the S-111 Portrayal Catalogue 2.0.0 (the folder that holds
`portrayal_catalogue.xml`, `ColorProfiles` and `Symbols`). The stream is what the current forecasts
of the data directory (SPEC-0261) say at that time. An arrow is drawn over the chart every 80
pixels where there is a value, pointing where the water goes, with the catalogue's symbol, colour
and size for its speed. Where several datasets cover a place, the one of the shallowest depth is
taken, and of those the latest issued.

| Speed in knots, from | 0 | 0.5 | 1 | 2 | 3 | 5 | 7 | 10 | 13 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Symbol `SCAROW0` | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 |
| Times its size | 0.4 | 0.4 | 0.4 | 0.2 a knot | 0.2 a knot | 0.2 a knot | 0.2 a knot | 0.2 a knot | 2.6 |

The picture carries no text, so it says neither the time nor the forecast's age. The answer gives
how many arrows were drawn and when the forecasts they come from were issued.

## Acceptance criteria

1. **Given** a speed, **then** the symbol and the size of the table are used.
2. **Given** a current, **then** its arrow points where the water goes, in the colour of its band.
3. **Given** a place or a time without a value, **then** no arrow is drawn there.
4. **Given** several current datasets at a place, **then** the shallowest, and of those the latest
   issued, is drawn.
5. **Given** a request without currents, **then** the picture is as before and no forecast is read.
6. **Given** a folder without the catalogue's colours or symbols, **then** there is no picture, and
   why is said.
7. **Given** the command line, **then** `--currents FOLDER TIME` asks for them, and it prints the
   number of arrows and the issue times.

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- Reading S-111 files into a data directory from a program: #986.
- Arrows at the file's own grid points, as S-111 places them: #1192 covers what else is not drawn;
  this takes a regular spacing on the picture.
- Water levels (S-104), which define no portrayal.
