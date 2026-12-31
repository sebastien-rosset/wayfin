# SPEC-0235: Pages of boat data on the watch

- **Charter job:** Monitor, Navigate
- **Owner:** product owner
- **Decision records:** ADR-0043, ADR-0003
- **Issues:** #1051
- **Builds on:** SPEC-0232 (the watch link), SPEC-0234 (the boat's values)

## User story

As a crew member, I want my watch to show the boat's data the way I choose, so that I can read it from
the helm, the winch or the bunk.

## Pages

| Kind | Shows | Chosen per page |
| --- | --- | --- |
| wind dial | apparent wind angle large, apparent and true wind speed, true wind angle, both angles as arrows | nothing |
| numbers | one to four values | the values |
| trend | one speed or depth now, and a line of the last while with its least and most | the value; 10, 30 or 60 minutes |
| next point | the point's name, distance, bearing, arrival time and cross-track error | nothing |

After the pages chosen comes the status page of SPEC-0232 (connected, records waiting, build, and
the recording), which cannot be removed.

A new watch has four pages: wind dial; numbers (speed over ground, true wind speed, depth); trend
(true wind speed, 30 minutes); next point. UP and DOWN turn the pages. Holding UP opens a menu to add,
remove, move and change them, and to choose the units of depth (m or ft) and distance (nm or km). The
choice is kept on the watch and needs no phone. START records and saves as before (SPEC-0232), on
every page.

Speeds are in knots and angles in degrees, P or S for those off the bow. An arrival time is the watch's
own time plus the time to go.

## Acceptance criteria

1. **Given** a new install, **then** the four pages above are there, in that order, followed by the
   status page.
2. **Given** UP or DOWN, **then** the page before or after is shown, the last followed by the first.
3. **Given** a change in the menu, **then** it is shown at once and is still there after the app is
   closed and opened.
4. **Given** a message of values, **then** each is shown converted to its unit, rounded as displayed.
5. **Given** a value not heard for 3 s, or no connection, **then** it is shown as `--` and no arrow or
   marker is drawn from it. A page says when the watch is not connected.
6. **Given** a trend, **then** it keeps a point every 30 s of each value a trend page names, for an hour,
   and time without the value is a gap in the line. A value no page names any more is forgotten.
7. **Given** bytes that are not a message, or a value's number the app does not know, **then** they are
   ignored.
8. **Given** an active course, **then** the next point's page shows it; **given** that the boat says there
   is none, **then** it says there is no course.
9. **Given** a trend page, **then** only speeds and depths can be chosen for it: a line of an angle
   would jump where it wraps.
10. **Given** values of a replayed log, **then** every page that shows one, and a trend with replayed
    points, says "REPLAY" across its top. A trend's line never has replayed and live points together.

## Design

![The pages, the state without data, and the menu](../docs/design/watch/pages.png)

Drawn for the fēnix 8, 51 mm. The screen is black, for night as for day. The figures are made up.

## Budgets

None in `goals/budgets.toml` applies.

## Out of scope

- A red night theme, and the empty states of the trend and next point pages as drawn frames: they
  follow criteria 5 and 8.
- The past of a value from before the app was opened: #1052.
- Alerts and the anchor watch: #1053.
- Choosing the pages from the boat or a phone.

## Decisions

Merging accepts them as written.

1. **The pages are chosen on the watch.** Alternative: a file on the boat's computer, sent to every
   watch, or Garmin's settings on a phone. A helm and a trimmer want different pages, and there is no
   phone offshore. Cost if wrong: a menu to replace.
2. **The watch builds trends from what it hears.** It needs nothing more from the boat, and starts
   empty each time the app opens (#1052).
3. **One app** records the wrist and shows the data, so one app runs on the watch through a watch of
   the crew.
4. **Whether the screen can be read without raising the wrist, and what it does to the battery, is not
   known.** Both are tried on the watch before this is called done.
5. **A replay is marked by a label** on the data pages (the maintainer, 2026-12-30). Alternative: a
   screen colour of its own, harder to read in sun. The status page has no values and no label. The
   label is not in the drawn design.
