# ADR-0056: The layers every screen shares: a map view crate, the renderer, thin platform shells

- **Date:** 2027-01-01
- **Decider:** product owner
- **Amends:** ADR-0003 (what a client crate may depend on), ADR-0014 (`mapview` is a core crate)

## Context

The app is to run on phones, tablets, computers and a helm display, and every one of them draws the
world map and the charts. The renderer (`chart-render`, ADR-0053) draws a picture given as data.
What is missing between the two is what every screen needs alike: which part of the world is on the
screen, how a drag or a pinch moves it, and the map turned into that data.

## Options

1. **In the app.** Simplest to start. The logic is then tied to the UI toolkit, cannot be used by
   another client (a web head, a picture from the command line) and is tested through a screen.
2. **In the engine.** Shared by everything, but the engine keeps no state of one screen (ADR-0003).
3. **A pure crate beside the core, used by the clients.** One more crate.

## Decision

Option 3. From the bottom:

| Layer | Crate | Holds | Platform code |
| --- | --- | --- | --- |
| Data | `engine`, `engine-api` | What the map and charts hold | none |
| Map view | `mapview` | Viewport, projection, gestures' effect, what is drawn of the world map | none |
| Drawing | `chart-render` | Drawing data to a GPU texture, on the screen's own device | none |
| App | `head` | Screens and input, in the toolkit of ADR-0004 | as little as the toolkit needs |
| Shell | one small crate or project for each platform that needs one | Entry point, packaging, what only that system offers | all of it |

- `mapview` is a core crate (ADR-0014): no UI, windowing or GPU code, tested on any machine. It
  depends only on `engine-api` and `geodesy`.
- A client crate may depend on `mapview` besides what ADR-0003 allows.
- A shell holds no screen and no navigation logic. A desktop needs none: `head` is the program.
- A shell may export the entry point its system asks for. `head-android` is on the unsafe allowlist
  for that alone: Android finds `android_main` by its name (`#[unsafe(no_mangle)]`).

## Consequences

- A change to how the map is moved or drawn is made once, and tested without a device.
- Chart pictures join the map view as further drawing data over the world map.

## Revisit when

A platform needs a different way of moving the map, or drawing data becomes too slow to build for
each frame and the renderer has to keep geometry on the GPU.
