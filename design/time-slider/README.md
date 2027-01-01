# Time slider: UX design

A control at the bottom of the screen that picks the time used for what is drawn. This folder is a
snapshot of the design on 2027-01-01, still being iterated. It is not a spec and holds no code for
the app. Issue #1275 tracks building it.

## Behaviour

- **View time and Now are separate.** The slider moves view time, which is only what gets drawn.
  Now stays real time and drives position, AIS, instruments, alarms and the autopilot.
- **Each screen has its own view time** and sends it with each request. The server holds none.
- **Looking away from now:** amber time chip, amber screen frame (dashed at night), a ghost boat on
  the route, and one tap back to Now.
- **Playhead:** fixed a third from the left. Drag the ruler or a lane, tap to jump, step, play.
- **Zoom:** 6 hours, 1 day, 3 days, 10 days, 1 year, by pinch or wheel.
- **Hiding:** after 8 s, only while live and unpinned. It shrinks to a time pill. A tap, the T key or
  a hardware button brings it back.
- **Clock:** the engine's date, not the OS clock, with its source. Scrubbing is disabled while the
  date is unknown.
- **Time zone:** the display zone setting, with UTC beside the view time.
- **Missing data:** hatched past the forecast horizon, blank where there is no value. Nothing is
  extrapolated.
- **Sizes:** wide screens get a label column; phones and 7 inch screens stack the controls. Targets
  are at least 44 px.

## At a point or along a route

The slider always says which it shows. Choosing the route is designed elsewhere.

- **At a point:** the boat, the map centre or a pin.
- **Along a route:** the place moves with the time. Lanes show the point of sail, current fair or
  foul, and the tide where the boat will be. A row shows waypoints at their times. The active route
  starts from real progress; any other route takes a chosen departure time. Outside the passage the
  lanes are empty and say before departure or after arrival.

## Lanes

Lanes can be added, removed and reordered. Each names its model and age. Pressing a lane's name
chooses its drawing, kept for each screen.

| Lane | Drawings (first is the default) |
| --- | --- |
| Wind | Barbs, curve |
| Current | Arrows (where the water goes), curve |
| Sky | Icons, cloud cover curve |
| Waves | Curve, arrows |

### Sky icons

The first rule that matches wins.

| Icon | Rule |
| --- | --- |
| Snow, freezing rain or sleet | The model's precipitation type says so |
| Rain, heavy rain | At least 0.1 mm/h, heavy from 7.5 mm/h |
| Fog | Visibility under 1 km |
| Cloud | Cover over 75% |
| Veiled sun or moon | Total over 75%, low and middle cloud under 25% |
| Sun or moon with cloud | 25 to 75% |
| Sun or moon | Under 25% |

An icon covering several hours shows the worst precipitation and the average cloud. There is no
thunder icon for now. A model without visibility cannot show fog.

## Tides, currents and light

Rising and falling tide, high and low water, flood and ebb, slack as a window, maximum streams, a
"tide I need" threshold, and night, dawn, day and dusk (civil twilight). Colour is never the only
cue. See the `Tides` screens.

## Open questions

- Return to Now by itself? Proposed: only under way, after 5 minutes untouched, with a 30 s
  countdown that can be cancelled.
- Fixed playhead (proposed) or a moving handle?

## Later ideas

Go windows, snapping to events, comparing two models, marking forecast run changes, comparing
departure times, a race countdown, replay, typing a date, and a rough weather mode.

## Files

`screens/` has one picture per artboard, with made-up data. `mockups/` has the design canvas sources.

`built/` has pictures of the slider (SPEC-0310) and of its lanes (SPEC-0311) as the app draws them.
