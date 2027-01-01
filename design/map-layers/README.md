# Map layers, time zones, and day and night: UX design

One layer control for everything drawn on the map, and time zones as one of its layers. A design
agreed in outline, not a spec. The pictures use sample data; the zone lines are drawn from the
built-in zone file and the coastline is simplified.

- `screens/`: a picture of every mock-up.
- `prototypes/`: pages that open in any browser; start at `index.html`. The layer control
  pages (1 to 4 and 12) can be clicked. In the chart page only the Clean view redraws the sample chart.
- `mockups/`: the design canvas sources.

Zone map and coastline: © OpenStreetMap contributors, made available under the
[Open Database License 1.0](https://opendatacommons.org/licenses/odbl/1-0/).

## The layer control

One Layers button opens one list: a side panel on a computer, a bottom sheet on a phone.

| Group | Layers |
| --- | --- |
| Charts | Vector charts and their parts (depth soundings, lights and light sectors, information boxes, restricted areas, caution areas, shallow-water pattern, data quality), raster charts |
| Areas | Time zones and route clock marks, day and night, my exclusion zones |
| Weather and sea | Tidal current arrows, wind, waves |
| Boats and routes | AIS targets, routes and waypoints, tracks |

- Groups fold, and a folded group says what is on or off.
- Views set many switches at once: Everything, Clean, Passage.
- Hidden chart parts show on the button ("Layers · 2 chart parts off").
- Hiding never disarms. Route checks still use hidden restricted areas and exclusion zones, and AIS
  alarms still sound.
- Own boat, dangers, buoys and beacons have no switch.
- A layer with no data says why instead of showing a dead switch.
- Each screen keeps its own choice, like the view time.

The chart parts are those SPEC-0278 can leave out. Wind and waves on the map, and user-drawn
exclusion zones, are not built.

## The time zone layer

| Part | What it shows | Mock-up |
| --- | --- | --- |
| Boundary lines | Only where the clock differs at the viewed time; zones on the same offset merge | 5, 6 |
| Labels | The time there, its UTC offset and the difference from the boat clock | 5, 7 |
| Open sea | The nautical zone by longitude, hatched or tinted, with a dashed label | 5, 7 |
| Route marks | Where the boat clock would change along the active route, with the arrival time there | 5, 10 |
| Tap card | Zone name, time, difference, next clock change, "Use as boat clock" | 5, 9 |
| Nothing to draw | "UTC−8 everywhere in view" | 8 |

- Off by default. Route marks have their own switch.
- Labels, lines and daylight saving follow the time slider's view time; away from now the
  "Viewing" tag shows.
- Never changes the boat clock by itself; only "Use as boat clock" does.
- Drawn under navigation aids, AIS, the boat and the route, and hides none of them.
- At ocean scale island zones under about 60 px get no outline, alternate zones are tinted, and
  each label carries the weekday.
- Night: dimmed with the rest of the screen, no tint brighter than the sea.
- The zone map is simplified to within 500 m, so a tap that close to a line names both zones.
- With no known date the layer says so and draws nothing.
- The zone map credit (ODbL) is on screen or on the About page.

The English Channel shows why lines follow the viewed time. In July UK waters are UTC+1, open sea
UTC+0 and France UTC+2. In January the UK line disappears, because UK time equals the open sea's.

## The day and night layer

Mock-ups 11 to 13.

- Off by default. A translucent shade over the map: day is clear, then civil, nautical and
  astronomical twilight and night are each darker than the one before.
- Lines mark sunset or sunrise (0.833 degrees below the horizon) and 6, 12 and 18 degrees below it,
  named dusk on the evening side and dawn on the morning side.
- Follows the view time, so dragging the time slider moves the shade.
- Drawn over land and water fills, under symbols, soundings, routes, AIS and the boat.
- On the night theme the lines dim and the shade stays; it never changes the colour theme itself.
- With nothing dark in view it says so, with the time of the next sunset here.
- A card gives the light at a place and the next times (SPEC-0304).
- At high latitudes a band may be missing, and nothing is drawn for it.

The engine already answers the times at one place (SPEC-0304). Where the boundaries run across a map
area is not yet a query.

## Open choices

Each has a proposal, which stands unless the product owner says otherwise.

1. Which route crossings are marked? Only entries into a country's waters. Marking every line would
   say "−1 h" then "+2 h" on a Channel crossing.
2. Is open sea drawn? Yes, hatched: it is what the engine answers today.
3. Are the three Views right? Everything, Clean and Passage, with saving your own later.
4. May a tapped zone become the boat clock? Yes; it needs a new setting value.
