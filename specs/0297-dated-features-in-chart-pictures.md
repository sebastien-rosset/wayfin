# SPEC-0297: Dated and seasonal features in chart pictures

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0052
- **Issues:** #1269 (part of #712)

## User story

As a navigator, I want a picture to show a seasonal buoy or a temporary restriction only while it
is there, so that I do not look for a mark that has been lifted for the winter.

## What this is

A chart gives a feature fixed dates (`DATSTA`, `DATEND`) or a season that returns every year
(`PERSTA`, `PEREND`). The rules pass them on as `Date` instructions, which were ignored. A request
for a picture now says when it is of; `engine-api` takes the current time when it does not.

## Acceptance criteria

1. **Given** a feature with fixed dates, **then** it is drawn only in a picture of a day from its
   start to its end, both included; with one of them, from it or up to it.
2. **Given** a season with no year, **then** the feature is drawn only in a picture of a day in one
   of its seasons; a season that ends before it starts runs over the new year.
3. **Given** a feature left out for its date, **then** it is counted.
4. **Given** a date that cannot be read, **then** it does not leave the feature out, and reading it
   does not panic.
5. **Given** a client of `engine-api` that names no time, **then** the picture is of now;
   `chart draw --at` names one.
6. **Given** a time, **then** the day that dates are judged by is the local one in the middle of
   the picture, by the time zone file, and not the day in UTC.
7. **Given** a range of days, **then** a feature there on any of them is drawn; an end before the
   start asks for the one day, and a range with no start begins now. `chart draw --until` names the
   end.
8. **Given** a picture of another day than today, or of more than one, **then** it says that it is
   not of now (S-98 C-15.6).

## Budgets

None of `goals/budgets.toml` applies.

## Out of scope

- The symbol that the rules draw on a dated feature stays: nothing here changes it.
- Times of day: a chart gives dates only.
- Showing the "Display Not Real Time" mark on a screen: #712.
