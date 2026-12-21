# SPEC-0001: Steel thread at production polish

- **Charter job:** Navigate
- **Decision records:** ADR-0003, ADR-0004, ADR-0006, ADR-0011, ADR-0012, ADR-0013

## User story

As a sailor at the helm, I want to see my boat moving on an accurate chart that I can pan, zoom
and rotate smoothly, day or night, so that I trust the app from the first minute.

This is a thin slice through every layer, built to production quality. It sets the bar for all
later work.

Not ready to implement: the design frames are missing ("To be linked" below) and the acceptance
criteria are a draft.

## Acceptance criteria (draft)

1. **Given** one NOAA ENC harbour cell, **when** compiled and opened, **then** it renders with S-52
   day palette, depth shading and the safety contour for the configured safety depth.
2. **Given** a recorded NMEA 0183 log, **when** replayed, **then** own ship moves on the chart with
   heading and COG vector, and the status strip shows position, SOG, COG and depth.
3. **Given** a Pi 5 at 1080p, **when** panning, zooming and rotating along the scripted path, **then**
   p99 frame time is within `render.frame_time_p99_ms_pi5` and the map follows the finger within
   one frame.
4. **Given** a tap on a buoy, **then** a bottom sheet shows plain-language facts, with raw
   attributes one tap deeper.
5. **Given** night mode, **then** the chart uses the S-52 night palette and no UI pixel exceeds the
   night-mode luminance limit.
6. **Given** a cold start with the cell compiled, **then** the live chart appears within
   `startup.cold_start_to_live_chart_s_pi5`.
7. **Given** the designed frames, **then** every screen state matches them in visual regression tests
   approved by the designer.

## Design

To be linked: frames for day, dusk, night; phone, 7" helm, desktop; empty (no charts), loading,
no position, stale position.

## Out of scope

Routes, AIS, alarms, plugins, weather, multiple cells and quilting.
