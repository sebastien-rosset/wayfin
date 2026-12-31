# SPEC-0253: forecast requests by email

- **Charter job:** Plan, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0038, ADR-0046, ADR-0003
- **Issues:** #983 (tracker #988). Builds on SPEC-0219 to SPEC-0221.

## User story

As a skipper offshore with only a satellite or radio email link, I want the text of a forecast request
and an idea of the reply's size, so that I can send it from whatever mail program the link uses and
spend as little air time as needed.

## What this is

A client asks for an area, wind or waves, a horizon, a step and a grid spacing, and gets the email to
send to **Saildocs** (`query@saildocs.com`, a free service that answers with a GRIB file): its
address, its one-line body and an estimate of the reply's size. The engine sends no mail and reads no
mailbox. The reply file is imported as any GRIB file is (SPEC-0219, SPEC-0220).

| Model | Name in the request | Wind asks | Waves ask | Furthest |
| --- | --- | --- | --- | --- |
| GFS | `GFS` | `WIND,PRMSL,GUST` | `HTSGW,DIRPW,PERPW` | 180 hours |
| IFS | `ECMWF` | `WIND,MSLP` | `HTSGW,DIRPW,PERPW` | 144 hours |

The body is `send MODEL:south,north,west,east|spacing,spacing|times|quantities`. The area is widened
outward to whole degrees, written as `47N,50N,130W,125W`. The times are `0,step..hours`, or `0,step`
when the horizon is one step. The step is 3, 6, 12 or 24 hours; the spacing 0.25, 0.5, 1 or 2 degrees.

The estimate is 1.5 bytes for each grid point, forecast time and value, wind counting as two values.

`cli` has `forecast request SOUTH WEST NORTH EAST [--wind] [--waves] [--hours N] [--step H]
[--spacing D] [--model gfs|ifs]`; both wind and waves, 72 hours, steps of 6 and 1 degree when not
said.

## Acceptance criteria

1. **Given** a request for GFS or IFS, **then** the address and the body are those above, for wind,
   waves and both.
2. **Given** an area with fractions of a degree, south or west of zero or across the antimeridian,
   **then** it is widened outward to whole degrees and written with N, S, E and W.
3. **Given** a request, **then** the estimate is the one above.
4. **Given** another model, neither wind nor waves, an area that is not one or goes around the world,
   or a step, spacing or horizon not listed, **then** it is refused.
5. **Given** the words of `forecast request`, **then** they ask what they say, with the defaults above.

## Tests

| Criterion | Test (path::name) | Kind |
| --- | --- | --- |
| 1, 3 | `engine/src/forecast/saildocs/tests.rs::a_request_says_what_is_wanted_and_how_large_the_reply_is` | unit |
| 2 | `engine/src/forecast/saildocs/tests.rs::the_area_is_widened_to_whole_degrees` | unit |
| 4 | `engine/src/forecast/saildocs/tests.rs::what_saildocs_is_not_asked_for_is_refused` | unit |
| 5 | `cli/src/forecast/tests.rs::a_request_by_email_is_asked_72_hours_at_a_degree_when_not_said` | unit |

## Out of scope

- A test on a real reply file, which shows what Saildocs sends (GRIB edition and packing): part of
  #983, added when such a file is at hand. GRIB1 is #984.
- Other models Saildocs has and subscriptions: #1129. Sending the mail is left to the link's mail
  program. A screen: #987.
