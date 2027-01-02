# SPEC-0319: The chart has almost the whole screen

- **Charter job:** Plan, Navigate
- **Owner:** Sebastien Rosset
- **Decision records:** ADR-0056

## User story

As a sailor on a small screen, I want the chart to have all of it until I ask for a control, so
that nothing I do not need hides it.

## Acceptance criteria

1. At start the menu button and the folded time slider are shown. They leave after 6 seconds
   with nothing opened from them; while the menu, a screen or sheet opened from it, or the
   unfolded time slider is open they stay.
2. A tap on the chart brings them back, and a tap takes them away again, folding a time slider that
   is not pinned. A tap that puts a card away does only that. A drag, a zoom and a pinch change
   nothing.
3. Without the controls, a small clock shows the time now. A tap on it brings the controls.
4. Looking at another time than now, the small clock is amber and says the date, the time and how
   far from now it is, and the amber frame stays: another time is never taken for now.

## Out of scope

- The dashboards, which the app does not have yet.
