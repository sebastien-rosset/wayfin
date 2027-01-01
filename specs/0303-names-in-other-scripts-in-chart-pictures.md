# SPEC-0303: Names in other scripts in chart pictures

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0053
- **Issues:** #1248 (part of #712)

## User story

As a navigator in foreign waters, I want a name that the chart gives in its own script to be
readable, so that I can match it with what is written ashore and said on the radio.

## What this is

Noto Sans has Latin, Greek and Cyrillic; a name in another script showed as empty boxes. More
fonts are committed and built into `chart-render`: Noto Sans for Arabic, Hebrew, Thai,
Devanagari, Bengali, Tamil, Sinhala, Myanmar, Khmer, Georgian and Armenian (SIL Open Font
License), Droid Sans Fallback for Chinese and Japanese (Apache 2.0) and Nanum Gothic for Korean
(SIL Open Font License). A letter that the face of a text does not have is taken from them,
upright and regular.

## Acceptance criteria

1. **Given** a name in one of those scripts, in any face, **then** every letter of it is drawn, on
   a machine with no fonts too.

## Budgets

None of `goals/budgets.toml` applies. The fonts add about 7 MB to the program.

## Out of scope

- The forms of Han characters particular to Japanese or Korean print, and characters outside the
  Basic Multilingual Plane.
- Other scripts: none is the official one of a coast with its own charts that we know of.
