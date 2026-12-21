# OpenCPN Next: 12-month technical redesign plan

Dec 19, 2026 · @Sebastien Rosset

## Summary

Rebuild OpenCPN as a **Rust navigation engine with a wgpu chart renderer**, driven by thin UI “heads”, and ship a beta that covers the core workflows of OpenCPN 5.14 in 12 months. Eight choices carry the design:

1. **Engine/head split.** One headless engine owns charts, sensors, navigation state and alarms. The desktop app, a Raspberry Pi helm display and a phone repeater are all clients of the same engine API.
2. **Rust for the core.** Chart files, NMEA, AIS and plugins are all untrusted input. Memory safety removes a whole class of bugs, and cross-compiling to aarch64, Android and iOS is easy.
3. **GPU-native chart engine on wgpu.** Charts are compiled once into a tiled, indexed store. Portrayal settings (safety depth, palette, display category) are shader inputs, so restyling is instant and the map runs at 60 fps on a Pi 5.
4. **One portrayal model for S-52 and S-101.** Both feed a shared drawing-instruction layer. S-101 is a planned workstream, not a later rewrite.
5. **WebAssembly component plugins.** Plugins are sandboxed and versioned through WIT interfaces, and one binary runs on every platform. This replaces today’s C++/wxWidgets ABI.
6. **Touch-first, map-first UX.** The chart fills the screen. Work is organised into Plan, Navigate, Anchor and Review modes, with day, dusk, night and rough-weather modes built into the design system.
7. **Time as a first-class dimension.** A shared timeline engine and gridded environment store drive live data, forecasts, climatology, tides and voyage replay. Every layer scrubs together.
8. **Native where it shapes the product.** Customisable dashboards, weather layers and weather routing are built into the engine and the modes. Plugins extend them at defined points (data sources, widget types, routing cost terms) and never bolt on beside them.

The UI toolkit is the riskiest choice. The plan leans toward **Slint** and settles it with a measured bake-off against Flutter and Qt by month 2.

Scope assumption: a core team of about 8–10 engineers plus one UX designer. Smaller teams stretch the roadmap; the order of work stays the same.

## Starting point: OpenCPN today

OpenCPN is a mature, GPL-2.0 C++ application built on wxWidgets and OpenGL. The current line is 5.14: [5.14.0 shipped in April 2026](https://pkgs-win.pages.dev/packages/o/OpenCPNOpenCPN) as a maintenance release, and [5.14.2 reached Debian testing in November 2026](https://tracker.debian.org/pkg/opencpn). It runs on Windows, macOS, Linux, Raspberry Pi and Android, and has a large ecosystem of plugins (radar, weather routing, dashboard, watchdog, o-charts).

**What it gets right, and the rewrite must keep:**

- It works fully offline on modest hardware.
- It reads a wide range of charts: S-57 ENC, S-63, BSB/KAP raster, MBTiles and the o-charts formats.
- S-52 portrayal is close to ECDIS behaviour, including mariner settings and quilting across chart scales.
- It connects to almost anything: NMEA 0183, NMEA 2000 gateways and Signal K.
- Its plugin ecosystem encodes years of domain knowledge.

**What limits it structurally:**

| Area | Today | Effect |
| --- | --- | --- |
| UI | Dense wxWidgets dialogs, mouse-first | Steep learning curve; poor on tablets and at the helm |
| Rendering | OpenGL fixed-function plus a CPU fallback | Hard to keep fast on modern GPUs and mobile; no path to Vulkan or Metal |
| State | Global singletons, UI thread does the work | Hard to test; jank under heavy AIS or chart loads |
| Plugin ABI | C++ classes tied to wxWidgets and compiler versions | One build per OS and architecture; any crash takes the app down |
| Chart pipeline | Parses cells at load and caches as SENC | Slow first load; restyling is costly |
| Standards | S-57 and S-52 | No S-101 path, though S-100 ECDIS became legal in 2026 |

**How the old code is still used:** OpenCPN 5.x becomes the behavioural reference. CI runs the same charts and settings through both renderers and compares the screenshots, and recorded NMEA logs through both alarm engines. Source code is used as a reference for behaviour, not copied (see the licence decision).

## Lessons from other sailing software

The best current tools treat weather and routing as part of navigation and let the sailor see how the router reached its answer. Most of them depend on subscriptions, cloud computing or Windows, and an open engine that routes offline on a Pi can fill that gap.

| Source | What it does well | What we adopt | Where in this plan |
| --- | --- | --- | --- |
| [Orca](https://www.yacht.de/en/sailing-knowledge/navigation/navigation-orca-navi-app-revises-weather-forecast-model-selection-and-animated-display-even-in-the-free-version/) | Clear charts from a rewrite with no legacy code; weather built into navigation; wind-against-current spotting; [offline weather along saved routes](https://getorca.com/changelog/app-2026.28.1/) and a [recommended-model indicator](https://getorca.com/changelog/app-2026.23.1/) | Hazard layers computed from the data (wind against current, lee shore); the model in use always shown; forecast cached along the plan | Timeline engine; UX |
| [PredictWind](https://predictwind.com/features/departure-planning) | Departure planning across dates and models; a text daily briefing. [Its departure planner ignores comfort settings](https://help.predictwind.com/en/articles/2884536-how-to-use-the-departure-planning) | Departure planner that applies comfort and safety limits; a plain-language passage briefing | Weather routing |
| [LuckGrib](https://apps.apple.com/mw/app/id1318450117?l=en-gb) | Uncertainty shown as standard deviation and probability; [constraint points left to port or starboard and heave-to routes](https://apps.apple.com/app/id1318450117); users value seeing what the router assumes | Uncertainty on the timeline and route; side-of-mark constraints; heave-to as a routing state; an explanation for every leg | Weather routing; AI features |
| [qtVlm](https://nauticalninja.pages.dev/sailing_guides/weather_routing/your-first-weather-route) | Free, runs from desktop to phone; a create, convert, simplify, optimise workflow | Route simplification into clean legs; an accuracy-versus-battery setting | Weather routing; compute profiles |
| [Expedition and Adrena](https://firstbeat.substack.com/p/offshore-racing-routing-software) | One environment for instruments, targets, routing, sail crossover, logging and replay. Expedition needs Windows and 16 GB of RAM, and [had land-avoidance problems in PredictWind’s tests](https://predictwind.com/weather-routing-technical-report) | Sail crossover charts in the polars; racing depth behind progressive disclosure; land avoidance from the charts, not hand-drawn areas | Weather and coastal routing; dashboards |
| [PredictWind router comparison](https://predictwind.com/weather-routing-technical-report) | Compared routers, OpenCPN’s included, across 15 courses on the same GRIB files | A public routing benchmark (archived GRIBs, standard polars, fixed courses) run in CI | Quality |
| Chartplotters (Garmin, Navionics, B&G) and Savvy Navvy | Automatic routing through channels using chart depth; very simple tide-aware routing for beginners | Coastal routing on the compiled depth index; a simple planning entry point | Coastal routing; UX |

## Goals, constraints, non-goals

Every architecture choice below is tested against these budgets. CI enforces each one on reference hardware.

| Goal | Measurable target |
| --- | --- |
| Smooth chart interaction | 60 fps pan, zoom and rotate at 1080p on a Raspberry Pi 5; 120 fps on desktop GPUs |
| Fast start | Cold start to live chart in under 3 s on a Pi 5 with a full US coastal ENC set compiled |
| Low power | Idle and underway CPU under 10% on a Pi 5; render only on change, never in a continuous loop |
| Memory | Under 500 MB resident with 2,000+ ENC cells and 200 AIS targets |
| Fully offline | Every navigation feature works with no network; downloads resume after interruption |
| Portrayal fidelity | Passes the IHO S-64:100 and S-164 test datasets for the S-52 behaviours in scope |
| Robust input | Parsers survive continuous fuzzing; a bad chart or malformed sentence cannot crash the engine |
| Learnable | New users complete route planning and anchor watch with no documentation in usability tests |
| Smooth time scrubbing | A 7-day, 0.25° forecast over an ocean passage scrubs at 30 fps or better on a Pi 5, with wind particles on |
| Fast weather routing | A 2,500 NM passage on a 7-day forecast solves in under 30 s on a Pi 5 and under 5 s on a laptop; a 5-day departure window in under 5 min on a Pi 5 |

**Hard constraints**

- Hardware floor: Raspberry Pi 4 (Vulkan via v3dv, or GLES 3.0). 32-bit armhf and GLES 2-only devices such as the Pi 3 are dropped.
- The display must stay usable in direct sunlight and in red-only night mode, with wet fingers or gloves.
- No account and no telemetry by default. Cloud services are optional add-ons.
- Existing user data imports in one step: routes, waypoints, tracks, settings and connections.

**Non-goals for the 12 months**

- IMO type approval as an ECDIS. The product stays a navigation aid, while being engineered to ECDIS-grade portrayal.
- Running existing C++ plugins unchanged. Key plugins are ported instead (see Extensibility).
- CM93 charts, legacy projections nobody uses, and the full long tail of OpenCPN settings.

## Target architecture

A single Rust engine holds every piece of navigation logic; the screens on top hold none. That lets a Pi at the nav station run the engine headless while a helm display, a laptop and phones all show the same state.

*Diagram: One engine serves every screen; plugins and drivers stay sandboxed (system architecture · heads, engine API, engine, inputs)*

The chart engine is highlighted because portrayal fidelity is the main technical risk. Inputs enter only through sandboxed or separate-process paths, so a bad chart, sentence or plugin cannot crash the chart display.

**Process model.** By default the engine and a native head share one process, with the API as an in-memory boundary. The same API is exposed over the network for web heads and multi-screen boats, so being remote is a deployment choice, not a separate code path.

**Concurrency.** Async I/O tasks feed the live data store; the store publishes immutable snapshots at up to 20 Hz. The renderer and UI read the latest snapshot through a wrapper whose lock is held for one pointer copy (ADR-0027; `arc-swap` if its benchmark ever requires it), and a dedicated render thread draws only when the snapshot, the view or an animation changes.

## Key technical choices

Two of these are hard to reverse, so they are settled first: the core language and the plugin interface. The UI toolkit is decided by measurement in month 2.

| Decision | Proposal | Alternatives considered | Why |
| --- | --- | --- | --- |
| Core language | Rust (2024 edition), async I/O on tokio | Modern C++23; Go | Memory safety for parsers of untrusted data; cargo cross-compiles to aarch64, Android and iOS; strong geo, serde and GPU crates. C++23 keeps contributors’ skills but not the safety. |
| GPU layer | wgpu (Vulkan, Metal, D3D12, GLES 3, WebGPU) | Raw OpenGL ES 3; bgfx; Skia | One shader language (WGSL) across all targets, including the browser. GLES 3 fallback covers older GPUs. |
| Map renderer | Custom tile-based renderer on wgpu | MapLibre Native with custom layers; OpenLayers or Leaflet in a webview | S-52 needs runtime safety-contour logic, conditional symbology, display priorities and SCAMIN. MapLibre’s style model cannot express these exactly; borrow its ideas (tiles, glyph atlases, symbol placement), not its engine. |
| UI toolkit (native heads) | Slint, pending the month-2 bake-off | Flutter; Qt 6/QML; Tauri plus a web UI; egui | Single-language stack; native wgpu texture embedding since [Slint 1.12](https://slint.dev/blog/slint-1.12-released); runs on the Pi without a desktop session; declarative UI with live preview. Flutter is the fallback if Slint’s iOS or accessibility support falls short. |
| Remote heads | Web client: TypeScript UI plus the renderer compiled to WASM | Native-only repeaters | Any phone or tablet on the boat’s Wi-Fi becomes a repeater with no install. |
| Internal data model | Signal K paths and SI units, with source, timestamp and quality on every value | OpenCPN’s internal structs; a custom schema | Known to the community, easy to bridge to Signal K servers and apps, avoids unit bugs. |
| Chart store | SQLite with R\*-tree, holding compiled vector tiles and raster pyramids; PMTiles for raster export | GeoPackage; flat SENC-style files | One file per chart set, transactional updates, indexed queries for picking and route checks. |
| Chart import tooling | Separate chart compiler; GDAL allowed there only | GDAL in the runtime | Keeps the runtime small. Compiling can run on a desktop, on the Pi, or ahead of time for prebuilt packs. |
| S-101 portrayal | Embedded Lua (5.4, pinned to the catalogues) running the official portrayal catalogue for S-101, and for S-57 if S-52 Annex A:100 is machine-readable | Hand-written rules; XSLT | [S-100 Part 9a defines Lua portrayal](<https://docs.iho.int/mtg_docs/com_wg/S-100WG/TSG5/Part%209a%20Portrayal%20(Lua)_3.0.0_bis.pdf>); running the catalogue keeps us in step with IHO updates. |
| Plugin interface | WebAssembly components on WASI 0.3 (WIT, Wasmtime in a separate host process) plus out-of-process native providers | A stable C ABI; scripting with Lua or Python | Sandboxed, language-neutral, one binary for every platform, versioned interfaces. |
| User data | SQLite with an operation log and hybrid logical clocks | XML files (today); a full CRDT library | Undo and redo, LAN sync between helm and nav station, and safe crash recovery. |
| Licence | MPL-2.0 for the engine and heads; Apache-2.0 for the plugin SDK and WIT files | Stay GPL-2.0-or-later; GPL-3.0 | Keeps iOS App Store distribution and commercial chart providers viable. Requires writing the code from scratch rather than porting GPL code. Needs sign-off from counsel and OpenCPN maintainers. |
| Time and gridded data | Engine-wide time model plus a chunked environment store (area × time × parameter, 16-bit floats, in SQLite) | Keep GRIB files and decode on demand; Zarr on disk; time handled per plugin | Decoding once makes scrubbing a GPU uniform change. One sampling interface serves rendering, dashboards and routing. |
| Routing optimiser | Native isochrone search on a time-dependent grid with chart masks, then local refinement and a vector route check | Port the weather\_routing plugin; external routing services | Proven method, works offline, parallelises well, and uses the same chart and weather data as the display. |
| Derived values and alarm rules | CEL expressions over Signal K paths | Lua; JavaScript; a custom mini-language | Typed, sandboxed, not Turing-complete and fast to evaluate, so users can’t write a rule that hangs the alarm engine. |
| Dashboard model | Declarative layout documents rendered by each head from one widget library | Per-head code; web dashboards (KIP-style) only | The same layout runs on the Pi, desktop and phone, syncs between them, and plugin widgets look native. |

### UI toolkit bake-off (weeks 3–8)

Each candidate builds the same slice: a full-screen chart surface from the shared wgpu renderer, a bottom sheet, a settings list with text entry, night mode, and an AIS list of 200 live targets. Measured on a Pi 5 with a 10" touch panel, a mid-range Android tablet, an iPad and a Windows laptop.

| Criterion | Measure |
| --- | --- |
| Map embedding | Frame time and copies per frame between renderer and UI (target: zero-copy, under 16 ms at the 99th percentile) |
| Input latency | Touch-to-photon delay during pan, measured by high-speed camera |
| Footprint | Resident memory and binary size on the Pi |
| Platform reach | Working builds on Pi (KMS, no desktop), Android, iOS, Windows, macOS, Linux |
| Accessibility | Screen reader on menus and lists; text scaling to 200% |
| Build simplicity | Number of languages and bridges in the build; time for a new contributor to change a screen |

Slint wins ties because it keeps the stack to one language. Flutter wins if Slint’s iOS support (still [a tech preview at 1.12](https://slint.dev/blog/slint-1.12-released)) or text input is not solid on the test devices.

### Stack versions as of December 2026

Development starts on the versions below. Seven capabilities released in 2026 change the design; they are listed after the table and applied in the relevant sections. Versions marked “check” release often enough that a newer one may exist at kickoff.

| Component | Role here | Latest found | Pin at kickoff | Note |
| --- | --- | --- | --- | --- |
| [Rust](https://infoq.com/news/2026/11/rust-1-100-never-types) | Core language | 1.100.0 (12 Nov 2026); 1.101 due about 24 Dec | 1.100 in rust-toolchain.toml, updated each release | Never type and core custom-allocator API now stable; the allocator API helps arena allocation in the tile pipeline |
| [wgpu](https://docs.rs/crate/wgpu/31.0.1) | GPU layer | 31.0.x (check) | 31.x; breaking releases about every 3 months | [v30 added explicit surface color spaces (HDR, wide gamut)](https://sourceforge.net/projects/wgpu.mirror/files/v30.0.0/) |
| [Slint](https://docs.rs/crate/slint/1.19.1) | UI toolkit (lead candidate) | 1.19.1 | 1.19.x | [1.16 multi-touch pinch and rotate](https://slint.dev/blog/slint-1.16-released); [1.17 drag and drop, tooltips](https://slint.dev/blog/slint-1.17-released); [1.18 experimental Vello renderer](https://blog.stackademic.com/slint-1-18-brings-flexbox-spring-animations-and-a-new-renderer-e12417666f80) |
| [Flutter](https://docs.flutter.dev/release/whats-new?linkId=8203151) | UI toolkit (fallback) | 3.50 with Dart 3.14 (11 Nov 2026) | 3.50.x for the bake-off | [3.44 improved Impeller on Vulkan and added desktop multi-window](https://flutter.dev/blog/whats-new-in-flutter-3-44) |
| [Qt](https://www.phoronix.com/news/Qt-6.12-LTS-Released) | UI toolkit (alternative) | 6.12 LTS (30 Sep 2026) | 6.12.x for the bake-off | QML hot reload, GPU Canvas Painter; 5-year LTS terms are mainly for commercial licences |
| [Wasmtime](https://corgea.com/research/wasmtime-51-0-1-cranelift-spillslot-jump-offset-sandbox-escapes-december-2026) | Plugin runtime | 51.0.1 (4 Dec 2026) | 48.x line (also patched on 4 Dec); confirm its LTS status | 20 security advisories on 4 Dec 2026, two rated 9.8; patching must be routine |
| [WASI](https://wasi.dev/releases/wasi-p3) | Plugin system interface | 0.3.0 (11 Jun 2026) | 0.3, target wasm32-wasip3 | Native async, stream and future types in the Component Model; WASI 1.0 expected late 2026 or early 2027 |
| [tokio](https://docs.rs/crate/tokio/latest) | Async I/O | 1.53.x | [1.51.x LTS (to March 2027)](https://docs.rs/crate/tokio/1.51.5) |  |
| [SQLite](https://phoronix.com/news/SQLite-3.54-Released) | Chart, environment and user stores | 3.54 (Oct 2026) | 3.54.x; never below 3.53 | [3.53 fixed a WAL corruption race present since 2010](https://habr.com/ru/articles/1022322/); we use WAL across several processes |
| [GDAL](https://lists.osgeo.org/pipermail/gdal-dev/2026-June/061675.html) | Chart compiler only | 3.13.1 (check for 3.14) | Latest 3.x | Also reads S-102, S-104 and S-111 HDF5 products |
| [Lua](https://lua.org/work) | S-100 portrayal scripts | 5.5.0 (Dec 2025) | 5.4.x for portrayal catalogues | 5.5 makes loop variables read-only and changes globals; keep the version catalogues are written for, and test 5.5 separately |
| [ONNX Runtime](https://mvnrepository.com/artifact/com.microsoft.onnxruntime/onnxruntime-android) | ML inference | 1.27.0 (Jun 2026; check) | Latest; quarterly releases |  |
| [candle](https://docs.rs/crate/candle-examples/0.9.2) | Rust-native ML | 0.9.x | Latest | Alternative to ONNX Runtime with no C++ dependency |
| [cel (cel-rust)](https://docs.rs/crate/cel/0.14.4) | Derived values and alarm rules | 0.14.x | 0.14.x |  |
| [Vello](https://docs.rs/crate/vello/0.12.1) | Vector rendering (evaluate) | 0.12.x | Evaluate only | GPU-compute 2D renderer on wgpu; candidate for symbol atlases and dashboard widgets |
| [MapLibre Native](https://maplibre.org/roadmap/maplibre-native/webgpu) | Base-map layer (new) | WebGPU backend on wgpu (since Oct 2025) | Latest | [C API takes a borrowed WebGPU device](https://maplibre.org/maplibre-native-ffi/reference/c/structmln__webgpu__context__descriptor.html), so it can share our device |
| [Signal K server](https://unpkg.com/signalk-server@2.30.0/docs/dist/Developing/Breaking_Changes.html) | Interoperability target | 2.30 (Node.js 22+) | Track v2 APIs | v2 Course, Resources and [Radar APIs](https://unpkg.com/signalk-server@2.30.0/docs/dist/Developing/REST_APIs/Radar_API.html) |
| [Raspberry Pi OS](https://fosdem.org/schedule/event/BMFQSE-raspberry-pi-gpu-drivers-from-bookworm-to-trixie) | Pi platform | Trixie with Mesa 25.0.7 | Trixie, aarch64 | Vulkan 1.3 on Pi 4 and 5 |
| [Browsers](https://web.dev/blog/webgpu-supported-major-browsers) | Web head | WebGPU in Chrome, Edge, Firefox 141+ (Windows) and 145+ (Apple Silicon Mac), Safari 26 incl. iOS | WebGPU first, WebGL2 fallback | Firefox on Linux and Android still in progress |
| [IHO standards](https://iho.int/fr/standards-in-force-0) | Charts and test data | S-100 5.2.1, S-101 2.0.0, S-102 3.0.0, S-104 2.0.0, S-111 2.0.0, S-52 Annex A:100 5.0.0, S-164 2.0.0, S-64:100 4.0.0 | As listed | S-164 test data entered force 12 Nov 2026 |

### Design changes from the review

1. **Plugins on WASI 0.3.** Async functions and native `stream<T>` replace hand-built polling, so sensor subscriptions become plain streams in WIT. Plugins target wasm32-wasip3, and the interface is planned to move to WASI 1.0 when it ships.
2. **Plugin host in its own process.** Wasmtime’s December advisories included sandbox escapes rated 9.8. WASM plugins therefore run in a separate low-privilege host process that reads engine snapshots through shared memory, giving two layers of isolation. Wasmtime patch releases are tracked like OS security updates.
3. **Radar through the Signal K Radar API.** Signal K now defines a vendor-neutral radar API with a protobuf spoke stream, with mayara-server as the reference implementation. The engine’s radar primitive consumes that API directly instead of a provider per brand. The engine also offers Signal K v2 Course and Resources endpoints, so existing Signal K apps work with it.
4. **S-100 data products beyond charts.** S-102 high-resolution bathymetry feeds the coastal-routing mesh where available. S-104 water levels and S-111 surface currents enter the environment store as time-varying layers. S-124 navigational warnings and S-122 marine protected areas become overlays and no-go inputs.
5. **One portrayal engine, if the standard allows.** IHO now publishes S-52 Annex A:100, a presentation library for showing S-57 ENCs in S-100 ECDIS. If it is delivered as an S-100 portrayal catalogue, one Lua engine renders both S-57 and S-101, replacing hand-written S-52 rules. This is checked in month 1; Rust keeps only the hot paths. Conformance uses S-164 and S-64:100 test data.
6. **Satellite and base-map layers via MapLibre Native.** Its WebGPU backend accepts our wgpu device, so satellite imagery, terrain and land base maps can be drawn under the charts (the satellite-hybrid view Orca users value) without writing a second map renderer.
7. **WebGPU-first web head.** WebGPU now runs in every major browser, including Safari on iOS, so the phone repeater uses the same WGSL shaders as native, with WebGL2 as fallback.

Unchanged by the review: Rust, wgpu, the engine/head split and the Slint-led bake-off. Slint’s 2026 releases (multi-touch gestures, desktop features, a Vello renderer) strengthen the lead; Qt 6.12 LTS and Flutter 3.50 remain credible fallbacks.

## Chart engine design

Charts are compiled once, when added, into a store built for the GPU. The runtime never parses raw cells, and changing mariner settings never triggers recompilation.

### Compile step (chart compiler)

1. **Ingest.** Read S-57 (ISO 8211) and S-101 cells, S-63 after permit decryption, BSB/KAP through GDAL, and MBTiles or GeoTIFF. Apply update files (.001, .002 and so on) during ingest.
2. **Normalise.** Map S-57 and S-101 features into one internal feature model that keeps every attribute portrayal needs: DRVAL1/2, VALSOU, VALDCO, QUAPOS, SCAMIN, light sectors and so on.
3. **Tile.** Cut features into a tile pyramid. Geometry stays in WGS84 lon/lat, quantised per tile. Areas are triangulated (earcut or lyon); lines keep their cumulative length for dash patterns.
4. **Index.** Build R\*-trees for picking, route checks and look-ahead. Record per cell its coverage (M\_COVR), compilation scale and the list of available depth contours.
5. **Raster.** Reproject raster charts to a WebP tile pyramid with chart-edge masks for quilting.

### Runtime rendering

- **Projection in the vertex shader.** Mercator by default; polar stereographic and transverse Mercator as options. Course-up and head-up rotation costs nothing.
- **Mariner settings as uniforms.** Safety depth, safety, shallow and deep contours, two- or four-shade depths, display category and palette are shader inputs. Each depth area carries its DRVAL1/2 values, so changing draft recolours the chart within one frame.
- **Safety contour.** Chosen per cell at runtime from that cell’s available contours, as S-52 requires, and drawn bold.
- **Draw order.** S-52 display priority, viewing group and the over-radar flag map to ordered draw buckets.
- **Symbols and text.** Instanced from an atlas; symbols rasterised from the SVG sources with resvg, text shaped with cosmic-text into SDF glyphs. Text declutters; **navigation-aid symbols never do**.
- **Complex lines and patterns.** Instanced along the line using stored distances; area patterns anchored to the world, not the screen.
- **Quilting.** A coverage service picks the best-scale cell for each tile, marks overscale areas, and uses stencil masks at cell edges.

### One portrayal model

Both portrayal paths emit the same drawing-instruction layer (point symbol, line style, area fill, text, with priority and viewing group):

- **S-52:** the S-52 Annex A:100 catalogue run by the same Lua engine, if IHO delivers it in machine-readable form; otherwise look-up tables and conditional symbology procedures written in Rust.
- **S-101:** the official Lua portrayal catalogue, run in a sandboxed interpreter. Results are cached per feature and recomputed only when a context parameter changes.

This keeps one renderer and makes S-101 an input format, not a rewrite. The IHO’s own transition makes it worth doing now: [S-100 ECDIS has been optional since 1 January 2026 and is required for new installations from 1 January 2029](https://www.admiralty.co.uk/s-100-timelines-explained), and hydrographic offices are producing S-101 ENCs alongside S-57 through the transition.

### Overlays

Own ship, AIS targets with vectors, routes, tracks (a GPU ring buffer), tidal stream arrows, GRIB fields (wind barbs, colour-mapped scalar fields, optional particle animation), and a **radar primitive** that takes polar spoke data and georeferences it on the GPU for radar overlay plugins.

## Timeline engine and environmental data

Time is part of the engine’s core, not a feature of one plugin. Every layer answers “what is the value here, at this time?”, so forecasts, climatology, tides, a planned route and a recorded voyage all move together when the user drags one timeline.

### Time model

- **Two clocks.** *Now* is real time and drives navigation and alarms. *View time* is where the user is looking. The display follows *now* until the user scrubs, and one tap returns to live. Alarms always run on *now*, whatever is on screen.
- **Time domains.** Every dataset declares one:

| Domain | Examples | Sampling |
| --- | --- | --- |
| Discrete steps | GRIB forecasts, ocean-current models | Interpolate between neighbouring steps |
| Continuous function | Tide heights and streams from harmonics | Evaluate exactly at any instant |
| Cyclic | Climatology by month or day of year | Wrap around the year; returns statistics, not one value |
| Recorded series | Own track, sensor history, AIS history | Read from the history store; downsampled by zoom |
| Events | Sunrise and sunset, tide turns, waypoint ETAs, model runs | Markers on the timeline |

- **One query interface:** `sample(dataset, position or area, time)` returns a value, its units and a quality flag (for example, past the forecast horizon or interpolated). The renderer, dashboards, routing and plugins all use it.

### Environment store

Gridded data is decoded once, on download, into a chunked store: tiles by area × time × parameter, stored as 16-bit floats in SQLite. Chunks are sized to upload straight to the GPU as texture slices.

- **Inputs:** GRIB 1 and 2 (pure-Rust decoder), NetCDF for currents and climatology, tide and current harmonics, and S-104 water levels and S-111 surface currents (HDF5).
- **Wind and currents interpolate as vectors** (u and v), not as speed and direction, so direction never “spins” between steps.
- **Multiple models side by side** (for example GFS, ECMWF, ICON), each with its run time, so routing and display can compare them.
- **Bandwidth-aware download.** Request only a corridor around the route, chosen parameters and resolution. The same request builder produces an email request (Saildocs style) for satellite links, and imports the reply.

### Rendering on the timeline

The two forecast steps on either side of view time are bound as a texture pair, and the shader blends them with one interpolation factor. Scrubbing is therefore a uniform change, not a data reload.

- **Layers:** wind particles, wind barbs, isobars, wave height and period, precipitation, currents, sea temperature, and climatology statistics such as gale probability and mean wind by month.
- **A route seen in time:** a ghost boat moves along the planned route to where it would be at view time, using polars and the forecast. That makes the plan visible on the chart, not hidden in a table.
- **Replay:** recorded voyages play back through the same engine, with instruments, AIS and weather in step, for debriefs and race analysis.

### Timeline control

One timeline strip, shared by every head, sits above the status bar when time-aware layers are on. It shows:

- Bands showing how far each forecast model reaches, and its run time
- Day and night shading
- Tide turns
- Waypoint ETAs from the active plan
- A play/pause control with speed options
- A “Live” button

On touch screens, a two-finger horizontal swipe on the chart also scrubs time.

## Weather routing and voyage planning

Weather routing is how routes get planned, not a separate tool. Draw a route in Plan mode and the engine immediately shows its timing, the weather along it and a suggested optimised alternative. All of these use the same route object, chart index and timeline as everything else.

### Why it is native

It meets four of the five tests for native features:

- It needs the chart (land and depth avoidance), polars, live and forecast weather, the route model and the Plan mode UI.
- It runs millions of polar and grid lookups per solve.
- A route through shallow water is a safety problem.
- Offshore sailors expect it.

As a plugin it would need its own copies of charts and weather, which is exactly the “bolted on” feel today.

### Inputs

| Input | Source |
| --- | --- |
| Boat performance | Polars imported from ORC, Expedition and CSV formats, plus polars learned from logged speed, wind angle and wind speed |
| Motoring rules | Motor when sailing speed drops below a threshold; engine speed and fuel limits |
| Comfort and safety limits | Maximum true wind speed and wave height, no-go upwind angle, avoid gybes at night, reef points |
| Weather | Any models in the environment store, including ensemble members |
| Currents | Ocean-current models and tidal streams |
| No-go areas | Land, and depths below the safety depth, from the compiled charts; traffic separation schemes and restricted areas from ENC; user-drawn exclusion zones |

### Optimiser

1. **Isochrone search** forward in time from the start, on a time-dependent grid. Steps are pruned against a precomputed raster mask of land and safety depth for the passage area. *(Superseded by ADR-0020: one search with mesh, isochrone and wait moves, resolution chosen by the router, and whole-leg checks against hazard distance fields.)*
2. **Refinement:** a local optimisation of the best path to remove grid artefacts, then a full route check against the vector chart.
3. **Parallel and incremental.** It runs on all cores (rayon). Underway, it re-solves from the current position whenever a new forecast arrives or the boat strays from the plan.

The cost function adds up time, a comfort penalty and a risk penalty. Users pick a preset (fastest, comfortable, conservative); the advanced view exposes the weights. Plugins can add cost terms in WASM, for example favouring a weather-routing gate in a race.

### Planning tools built on the optimiser

- **Departure planner:** solves for each departure time across a window (for example every 3 hours for 5 days). Results show as a grid of ETA, maximum wind, share of upwind sailing and a comfort score, answering “when should we leave?”.
- **Ensembles and model comparison:** solves per model or ensemble member and draws the spread of routes. Narrow spread means a robust plan; wide spread is flagged.
- **Route comparison:** the user’s own route and the optimised route side by side on the same timeline, with leg-by-leg wind, waves and speed.
- **Laylines and target speeds:** live, from the same polars and wind data, shown on the chart and on dashboards.

### Output

The optimised result is an ordinary route with a time attached to each point. It can be edited, checked, sent to the autopilot, and exported as GPX or RTZ. The timeline’s ghost boat and the dashboards’ “plan versus actual” widgets read the same object.

## Coastal routing: channels, depth and land avoidance

One router handles the whole passage, dock to dock. Near the coast it searches a navigation mesh built from the charts; offshore it runs the weather isochrones. The two are joined at the coastal boundary, so a passage like San Francisco to Hawaii comes out as one route.

### Navigable-space model (built when charts are compiled)

- **Navigation mesh.** Sea areas become a constrained triangulation, with land, coastline and hazards as fixed edges. Each triangle records its minimum charted depth (depth areas, soundings, dredged areas, and S-102 gridded bathymetry where published) and the quality of its survey (CATZOC in S-57, quality of bathymetric data in S-101).
- **Preferred paths.** Fairways, recommended tracks, navigation lines, dredged channels and traffic separation lanes (with direction) are marked as preferred edges. Pairs of lateral marks are matched into virtual channel gates.
- **Clearances and rules.** Bridge and overhead-cable vertical clearances, restricted areas and their restrictions, anchorages, cable and pipeline areas, and marine reserves are recorded as attributes.

The mesh holds raw depths, not your boat’s limits, so changing the boat profile or the tide never requires a rebuild.

### At query time

1. **Apply the boat profile:** draft plus under-keel clearance, air draft against bridges and cables, beam against narrow channels.
2. **Apply the tide.** Usable depth = charted depth + predicted tide height at the time the boat arrives there. The search is time-dependent, so it can find a tidal window (“cross the bar after 15:40”) or add a wait at an anchorage.
3. **Search:** time-dependent A\* over the mesh. The cost combines distance and time (with tidal streams), a penalty for coming close to shoals and hazards, a bonus for staying in channels and fairways, correct direction in traffic lanes, and fewer course changes.
4. **Smooth and simplify** with a funnel algorithm, the standard path-smoothing method for navigation meshes. Turn points are placed at sensible marks, not arbitrary positions.
5. **Verify** every leg with the vector route check at the user’s safety settings. A route that fails is never shown as valid.

### Safety rules for automatic routes

- Never route through areas with no chart coverage or with overscaled data.
- Penalise poorly surveyed areas and show their survey quality along the route.
- Show a depth profile and the minimum air clearance for every route, not just a line.
- Label automatic routes as suggestions; editing a leg reruns the check immediately.

### Target

Tap a destination in a harbour 30 NM away and get a checked, tide-aware route in under 1 s on a Pi 5. Mesh size is a few MB per region.

## Compute profiles: opt-in heavy features

Navigation-critical work never competes with heavy features. Heavy features are opt-in, sized to the device, and can run on a stronger computer on the boat’s network.

### Feature tiers

| Tier | Examples | Default |
| --- | --- | --- |
| Core | Chart rendering, sensors, alarms, AIS, route check, coastal routing, single-model weather routing | Always on; fits the Pi 4 budget |
| Enhanced | Wind particle animation, high-resolution regional models, multi-model comparison, voyage replay | On when the device profile allows |
| Heavy | Ensemble routing, wide departure windows, large high-resolution areas, polar learning, on-device ML and language models | Opt-in per feature, with an estimate shown first |

### Device profiles

At first run the engine measures cores, memory, GPU class and power source, then picks a profile: **Lite** (Pi 4, phone on battery), **Standard** (Pi 5, tablet) or **Workstation** (laptop, desktop). Every setting can be changed by hand under Settings > Performance.

### How heavy work is run

- **Declared budgets.** Every heavy job, built-in or plugin, declares peak memory, CPU time and GPU memory. The scheduler only starts it if the budget fits.
- **Isolation.** Heavy jobs run in a separate low-priority worker pool. On Linux they also get cgroup CPU and memory limits. Rendering, ingest and alarms keep reserved cores and memory.
- **Power and heat aware.** Heavy jobs pause on battery below a threshold or when the Pi starts thermal throttling, and can be set to run only on shore power.
- **Cost shown up front.** Before starting, the UI shows an estimate, for example “Ensemble routing: about 4 min here, about 25 s on the nav-station laptop”. Jobs can be cancelled, resume from checkpoints, and cache their results.

### Offload

- **On board:** any engine can register as a compute node on the boat’s network. Routing jobs are pure functions of their inputs (weather chunks, polars, mesh, settings), so they can run on the most capable machine. The result is always re-checked locally against the chart.
- **Off board:** optional cloud or self-hosted compute for boats with good connectivity. It is off by default and never needed for any feature.

WASM plugins are held to the same budgets through fuel and memory limits.

## ML and AI features

AI proposes, and the deterministic engine decides. Models help plan, adjust and learn, but every route they suggest passes the same chart check, and no model sits in the alarm or autopilot path.

### Plan

- **Passage planning in plain language.** “Leave Saturday, reach Half Moon Bay before dark, nothing over 25 knots.” A language model turns this into a structured routing request (departure window, arrival constraint, comfort limits). The engine solves it, and the model explains the trade-offs. The model calls the engine API as tools; it never draws a route itself.
- **Passage briefings.** A plain-language summary built from the solved route, forecast spread, tidal gates, hazards and daylight. Generated from templates by default, with optional language-model phrasing.
- **Forecast correction.** Corrects model wind against this boat’s own instrument history (“you typically see 15% more wind than GFS here”), and blends models weighted by their recent skill. AI weather models are handled as data sources in the environment store, like any other model.

### Adjust

- **Re-route advisor.** Underway, it notices when observed wind diverges from the forecast or a new forecast changes the picture, then proposes a re-route with an explanation. The user accepts or ignores it.
- **AIS intent prediction.** Predicts likely tracks from traffic patterns learned from AIS history (lanes, turns at waypoints) and shows them as a probability cone. This gives earlier warning, but the standard CPA alarm stays the authority.
- **Sail and trim suggestions** from sail crossover charts and learned performance.

### Learn

- **Learned polars.** Fitted from logged speed, wind angle and wind speed, filtering out tacks, gusts and sea state, with a confidence value per cell and per sail plan. It also flags slow performance drift, such as a fouled bottom.
- **Sensor calibration and anomalies.** Proposes calibration fixes for boat speed, compass deviation and wind-sensor alignment. Flags unusual trends in batteries, engine or bilge.
- **Preference learning.** Adjusts routing cost weights from routes the crew accepted or rejected and from comfort ratings after passages.
- **Logbook and voyage summaries** generated from recorded data and events.
- **Voice.** Hands-free questions and alarm readouts with on-device speech recognition.

### Technology

| Part | Choice | Tier |
| --- | --- | --- |
| Small models (polars, calibration, anomalies, AIS intent) | Classical ML and small networks, run with candle or ONNX Runtime | Core or Enhanced |
| Training data | The history store and logged routes; training on board for per-boat models | Heavy |
| On-device language model | A quantised small model via a llama.cpp-compatible runtime | Heavy, on capable hardware only |
| Cloud language models | Optional providers as plugins; off by default | Opt-in |
| Assistant interface | The engine API also offered as an MCP server, so any MCP-capable assistant can plan with the engine under the same checks | Native |

### Guardrails

- Every AI-proposed route goes through the vector route check and is labelled as a proposal until accepted.
- Models never acknowledge, silence or change alarms, and never write to the autopilot.
- Every suggestion shows its inputs and confidence.
- Learning stays on the boat. Any sharing is opt-in and anonymised.
- Each model has an evaluation set in CI, built from archived voyages, forecasts and AIS data.

### In the 12 months

Within the year: learned polars, sensor calibration, the MCP tool interface, template briefings, and a natural-language planning prototype behind a flag. After 1.0: AIS intent prediction, forecast correction and preference learning, because they need months of logged data to train and evaluate.

## Navigation core, sensors, data model

All sensor data flows into one typed, timestamped store. Every consumer (renderer, alarms, UI, plugins) reads immutable snapshots of it, so no reader holds a lock beyond a pointer copy and every computation can be replayed from a log.

### Sensor ingest

| Source | Transport | Implementation |
| --- | --- | --- |
| NMEA 0183 | Serial, TCP, UDP | Async readers; checksum and plausibility filters; automatic baud-rate detection on serial ports |
| NMEA 2000 | SocketCAN on Linux; Actisense, Yacht Devices and iKonvert gateways | PGN decoding from the canboat database, vendored at a pinned release and turned into Rust tables by a script (ADR-0026); fast-packet reassembly |
| Signal K | WebSocket deltas, REST | Client by default (v1 stream and v2 APIs) with mDNS discovery; the engine also serves v2 Course and Resources endpoints |
| AIS | Any of the above | Full message-type decoding; class A/B, AtoN, SART, MOB and EPIRB handling |
| Internal GNSS | Platform location APIs on Android and iOS | Lower priority than boat sensors unless they go stale |

**Source management.** Each Signal K path can have several sources with a priority order and a staleness timeout. When the primary GPS goes quiet for longer than its timeout, the next source takes over, and the switch raises a caution. This is a common failure on boats that OpenCPN handles poorly today.

### Navigation services

- **Geodesy** on GeographicLib’s algorithms (geographiclib-rs): great-circle and rhumb-line legs, cross-track error, ETA with current set and drift.
- **Routes, waypoints and tracks** with GPX 1.1 and IEC 61174 RTZ import and export; S-421 route exchange once stable.
- **Route check against the chart.** Each leg is buffered by a set clearance and tested against depth areas shallower than the safety depth and against hazards (rocks, wrecks, obstructions with VALSOU). This is ECDIS-style route checking, which OpenCPN lacks.
- **Look-ahead while underway.** A forward sector based on COG, SOG and time is checked every few seconds against the same index.
- **AIS collision assessment:** CPA and TCPA, target tracking with lost-target handling, and guard zones.
- **Anchor watch:** the drop point and swing radius from the GPS, accounting for antenna offset, with a configurable drag alarm.
- **Autopilot output:** NMEA 0183 APB and RMB, and NMEA 2000 navigation PGNs. Behind an explicit enable switch, with an output watchdog.
- **Tides, currents and weather** come from the environment store and timeline engine (see Timeline engine and environmental data).

### Alarms

One alert manager modelled on bridge alert management. Every alert has a priority (alarm, warning or caution), a source, and defined behaviour for acknowledge, silence and escalation. Alarms can be routed to sound, the screen, a buzzer on a Pi GPIO pin, or a phone repeater, so a skipper below deck still hears the anchor alarm.

### User data

Routes, waypoints, tracks, settings and boat profiles live in SQLite as an operation log with hybrid logical clocks. That gives undo and redo, crash safety, and conflict-free sync between a helm display and a nav-station laptop over the local network. A one-step importer reads OpenCPN’s navobj.xml, opencpn.conf, GPX layers and connection settings.

## Integration with chartplotters

The engine works alongside Garmin, B&G and Raymarine helm displays rather than replacing them. Live data and the active leg go over NMEA 2000 to every brand. The full experience reaches the helm screen as a web app. Route libraries and weather files move by file or through partner connectors, because each brand handles them differently.

### Four integration paths

| Path | What it carries | Garmin | B&G / Navico | Raymarine |
| --- | --- | --- | --- | --- |
| NMEA 2000 output | Instrument and derived data, AIS, alerts, the active leg (XTE, bearing and distance to waypoint) | Yes; [129283, 129284 and 129285 feed its navigation data](https://www8.garmin.com/manuals/webhelp/GUID-1415AAD0-FE63-42A6-8F8D-DB713D616122/EN-US/GUID-3B1A2B2F-BDA2-424C-8E6E-554FE98D424D.html) | Yes | Yes ([supported PGNs](https://docs.raymarine.com/87465/en-US/latest/SupportedNMEA2000PGNs-374CE059.html)) |
| Web app on the helm display | Dashboards, weather timeline, route plans, alarms | [OneHelm](https://panbo.com/garmin-onehelm-html5-1-lumishore-seakeeper-and-shadow-caster/), on supported models | [Web app tiles](https://www.npmjs.com/package/signalk-mfd-plugin), direct Ethernet | [LightHouse apps](https://www.victronenergy.com/media/pg/CCGX/en/marine-mfd-integration-by-app.html) |
| File exchange | Routes, waypoints, tracks; GRIB where accepted | GPX on card | GPX on card; GRIB via PredictWind | GPX on card |
| Partner connector | Wireless route sharing | [ActiveCaptain sync](https://apps.apple.com/bm/app/id1116089313?l=en-gb); no public interface found | [Built-in PredictWind routing](https://bandg.com/bg/type/weather); no third-party route API found | [Precedent: Orca route sharing to Axiom](https://www.raymarine.com/en-us/about-raymarine/newsroom/raymarine-links-with-orca-navigation-app) |

### NMEA 2000 output

- Writes instrument data and derived values (true wind, VMG, set and drift), AIS targets including those from satellite or internet sources, and alerts.
- **Active leg only.** When the engine navigates, it broadcasts cross-track error, navigation data and the current route or waypoint, so helm displays and the autopilot follow it. Plotters are not reliable at storing routes received this way; [users report 129285 not being received](https://expedition.boardhost.com/viewtopic.php?id=2164).
- Off by default, behind the same output watchdog as autopilot commands, and announced on the bus with its own device identity. Traffic goes through a certified gateway, because NMEA 2000 certification applies to hardware products.

### Web app on the helm display

- The engine announces the web head to displays on the boat network with mDNS, in each brand’s discovery format. Navico displays need the engine on the same Ethernet segment.
- **Display-browser mode.** Built-in display browsers are assumed to lack WebGPU and to have little memory. This mode uses WebGL2 or Canvas, lighter widgets, large touch targets, and follows the display’s day and night mode where the brand exposes it.
- Support is model-specific, so a compatibility matrix is maintained from real displays in the device lab.

### File exchange

- GPX 1.1 import and export everywhere, plus each vendor’s preferred route format where it differs. Routes are simplified to the waypoint limits of the target brand before export.
- GRIB export cut to the route corridor for displays that accept GRIB files.
- A one-step “Export for helm display” that writes everything to a card or USB stick with the right names and folders.

### Partner connectors

- Wireless route sharing is a plugin edge per brand, built on each vendor’s partner programme. Raymarine first, because [it already shares routes with Orca over Wi-Fi](https://panbo.com/?p=107248) and [has a partner integration programme](https://docs.raymarine.com/81406/en-US/latest/PartnerIntegration-FE38E41A.html). Garmin and Navico follow if they agree to open an interface.
- Weather is not pushed to displays as files in general. The helm web app is the way weather reaches those screens.

### Watch list

- NMEA OneNet (NMEA 2000 over Ethernet and IP): [first products are certified](https://oceannews.com/news/milestones/airmar-achieves-worlds-first-onenet-product-certification); support is added when plotters adopt it.
- [Raymarine LightHouse 5](https://docs.raymarine.com/81406/en-US/latest/LightHouse4NewFeatures-29FEF819.html), expected in 2026, may change its app and partner interfaces.

## UX redesign

The chart is the app. Controls show up only when the task needs them, and the same layout works with a mouse at the nav station and with a wet thumb at the helm.

### Principles

1. **Map-first.** The chart fills the screen. Chrome is a slim status strip (position, SOG, COG, depth, active alarm) and one action button.
2. **Modes, not menus.** Four modes reshape the screen around the job:
   - **Plan:** route drawing, the route check, tides and weather along the route.
   - **Navigate:** next waypoint, XTE, ETA, AIS threats, look-ahead.
   - **Anchor:** swing circle, drag alarm, wind and depth.
   - **Review:** tracks, logbook, playback of recorded voyages.
3. **Tap anything to learn about it.** Tapping a buoy, light, AIS target or route leg opens a bottom sheet with plain-language facts first (“Green light, flashing every 4 s, visible 5 NM”) and the raw S-57 attributes one tap deeper.
4. **Progressive disclosure.** Sensible defaults from a boat profile (draft, air draft, beam) set safety depth and contours. Expert settings are searchable, not buried in nested tabs.
5. **Every action has a keyboard path.** On desktop, a command palette (Ctrl/Cmd-K) reaches every action and setting.

### Conditions at sea

| Condition | Design response |
| --- | --- |
| Bright sun | High-contrast theme, thicker lines, bold type; an S-52 day-bright palette for the chart |
| Night | Dusk and night palettes apply to the **whole UI**, not just the chart. No white pixel survives in night mode |
| Wet screen, gloves, motion | Rough-weather mode: touch targets of at least 12 mm, no swipe-only actions, confirmation for destructive taps, a one-tap screen lock against phantom touches |
| Small and large screens | Phone portrait, tablet, 7" helm panel and 27" desktop from one adaptive layout |
| Hands busy | Large instrument tiles; optional voice readout of alarms |

### First run

A guided setup takes a new user from install to a live chart in a few minutes:

1. Choose a region and download free ENCs (NOAA and other hydrographic offices that publish them), compiled in the background.
2. Auto-discover connections: Signal K servers via mDNS, NMEA on serial ports, NMEA 2000 gateways.
3. Enter boat dimensions to set safety values.

### Dashboards

Dashboards are built in and data-driven. Any value the engine knows (live, derived, historical or forecast) can go in a widget, and each screen keeps its own layout.

**Widget library.** Number, analogue gauge, wind instrument (apparent and true), compass rose, graph with history window, bar and tank level, attitude, timer, AIS threat list, tide curve, depth profile, alarm status, and “plan versus actual” (ETA, cross-track error, performance against polar).

**Layout.**

- Responsive grid with breakpoints, with swipeable pages.
- Edit mode by long-press: drag, resize, swap widget types.
- Overlay mode puts instruments over the chart; split mode places them beside it.
- Layouts are saved per device: a 7" helm display, the nav-station laptop and a phone each keep their own.

**Starting layouts.**

- Templates for sailing, motoring, racing, anchoring and night watch.
- On first connection, the engine proposes pages from the data it can see. For example, wind data on NMEA 2000 adds a wind page.

**Derived values.** True wind, VMG, polar performance, set and drift, leeway and time to layline are computed natively. Users can add their own derived values and alarm rules in a small, safe expression language (CEL is the candidate: typed, sandboxed, not Turing-complete), such as `depth < 3 && sog > 2`.

**History.** Every value is recorded in a tiered time-series store: full rate for 24 hours, 1-minute averages for 90 days, compressed blocks in SQLite. So graphs, the timeline and voyage replay all draw from one source.

**Cockpit-legible.** Type sizes are set by viewing distance, not points; night palette and rough-weather sizing apply.

**Portable.** Layouts are plain declarative documents: synced between devices, exportable and shareable. Plugins add widget types the same way, so plugin widgets match the built-in look.

### Alarms

Alarms share one visual language by priority, always appear in the same place, and need explicit acknowledgement.

### Design system and validation

One token-based design system (colour, type, spacing, touch sizes) drives the native and web heads, including day, dusk, night and rough-weather modes. Clickable prototypes are tested with sailors from month 2. Usability sessions on the water at months 6, 9 and 11 gate each UX release.

## Extensibility: plugin model

Plugins move from in-process C++ to two sandboxed tiers. Plugins describe what to draw and show, and the engine does the drawing. That is what lets one plugin binary run everywhere without crashing the host.

### Native or plugin: the decision rule

A feature is **native** if it meets any of the five tests below. Everything else is a plugin. Most native features still expose plugin points, so the usual answer is “native framework, pluggable edges”.

1. **Safety.** It changes what the navigator trusts: chart portrayal, position-source selection, alarms, route safety checks.
2. **Cross-cutting.** It needs deep access to three or more core subsystems (charts, time, live data, routes, Plan or Navigate mode). An API exposing all of that would be bigger and less stable than the feature.
3. **Product shape.** It defines how the app feels, so it must follow the design system, modes and night palette exactly.
4. **Performance.** It runs tight loops over core data: rendering, gridded weather, routing over chart masks.
5. **Expected by most users.** Most cruising and racing sailors expect it on day one.

A feature is a **plugin** when it is niche or regional, ties to a specific vendor, service or device, uses closed or commercial code, is experimental, or offers an alternative opinion on a native algorithm.

| Feature | Decision | Native part | Plugin edge |
| --- | --- | --- | --- |
| Chart portrayal (S-52, S-101) | Native | Compiler, portrayal, renderer, quilting | Native providers for encrypted commercial formats |
| Dashboards | Native | Layout engine, widget library, derived values, history | Widget types defined declaratively; derived values computed in WASM |
| Timeline and weather layers | Native | Time controller, environment store, interpolation, GPU layers | Data sources (download services, file formats, regional models) |
| Climatology | Native | Cyclic time model, statistics layers | Dataset packs |
| Weather routing | Native | Optimiser, polars, departure planning, ensembles, chart avoidance | Cost terms, polar sources, alternative optimisers |
| Tides and currents | Native | Harmonic prediction, stream layers | Regional prediction sources |
| Laylines and target speeds | Native | Computed from polars and live wind | None |
| Alarms | Native | Alert manager, standard alarms | Custom rules as expressions |
| Logbook | Native core | Automatic entries from live data and events, export | Crew, maintenance, social sharing |
| Radar overlay | Split | GPU radar primitive | Signal K Radar API servers; native providers only where none exists |
| Autopilot | Split | Standard NMEA 0183 and NMEA 2000 outputs | Brand-specific control (pypilot, Raymarine and so on) |
| Race start tools | Plugin (first-party) | None | Start line, timer, distance to line |
| Weather fax, NAVTEX, celestial navigation, SAR patterns | Plugin | None | Whole feature |
| Points of interest and community data | Plugin | None | Whole feature |
| Coastal and channel routing | Native | Navigation mesh, tide-aware search, route check | Local knowledge layers (preferred passages, seasonal closures) |
| Compute profiles and offload | Native | Scheduler, budgets, on-board compute nodes | Cloud or self-hosted compute back-ends |
| ML and AI | Native framework | Inference runtime, learned polars, calibration, MCP tool interface, guardrails | Language-model providers, extra models (for example AIS intent for a region) |
| Chartplotter integration | Native framework | NMEA 2000 output, helm-display web app announcer, file exchange | Vendor partner connectors for wireless route sharing |

The rule is reapplied at each gate. A plugin that most users install, or one that keeps asking for deeper core access, becomes a candidate for going native.

### Tier 1: WebAssembly components (the default)

- Run in Wasmtime on WASI 0.3, inside a separate low-privilege host process, with interfaces defined in WIT and versioned semantically. Sensor subscriptions are native streams. A plugin built against interface 1.x keeps working across engine releases.
- **Capabilities, not raw access.** A plugin declares what it needs (read sensor paths, write waypoints, draw a map layer, show a panel, make network requests) and the user approves at install.
- **Map contributions** are feature collections with styles, raster overlays, or the radar spoke primitive, all rendered by the engine.
- **UI contributions** are declarative: forms, lists, instrument tiles, charts and commands, drawn by each head in the shared design system. So a plugin’s panel works on the Pi, the desktop and the phone repeater unchanged.
- Write plugins in Rust, C or C++ (wasi-sdk), Go, Python (componentize-py) or JavaScript (jco). Fuel and memory limits stop runaway plugins.

### Tier 2: native providers (out of process)

For work that needs hardware or closed code: SDR receivers, radar scanners not yet covered by the Signal K Radar API, and encrypted commercial charts. A provider is a separate process that talks to the engine over a local socket using the same WIT-derived schema. It can crash without taking the chart down. OpenCPN already uses a version of this pattern: o-charts decryption runs in a separate helper process.

### Distribution

A signed plugin catalogue (Sigstore signatures). WASM plugins ship one artifact for all platforms; native providers ship per platform.

### Migration of the existing ecosystem

Running legacy C++ plugins is out of scope; their API is tied to wxWidgets and OpenGL. Instead:

| Plugin | Plan |
| --- | --- |
| Dashboard | Replaced by native dashboards; its instrument types become built-in widgets |
| GRIB | Replaced by the native timeline, weather and climatology layers |
| Weather routing | Replaced by native weather routing; its polar and configuration files import directly |
| Radar | Engine radar primitive reads the Signal K Radar API (mayara-server reference); native providers only for scanners it doesn’t cover |
| o-charts | Native provider; needs agreement with o-charts on their decryption component |
| Watchdog | Replaced by built-in configurable alarms |
| Others | Porting guide, templates and an SDK; ports welcomed from authors |

## Quality, safety and performance engineering

A chart plotter that draws a rock in the wrong place is worse than none, so correctness is tested by machine from week 1, not left to a beta.

| Practice | What it covers | How |
| --- | --- | --- |
| Portrayal conformance | S-52 behaviour, safety contour, display priority, SCAMIN | IHO S-164 and S-64:100 test datasets rendered headless (wgpu on lavapipe and WARP); perceptual image diff against expected results |
| Differential rendering | Regressions against today’s behaviour | The same cells and settings rendered by OpenCPN 5.14 and the new engine; differences triaged, not auto-failed |
| Fuzzing | ISO 8211, BSB, NMEA 0183, NMEA 2000, AIS, GRIB, GPX, RTZ parsers | cargo-fuzz in CI plus OSS-Fuzz; any crash blocks release |
| Replay tests | Alarms, source failover, CPA and TCPA, anchor drag | Recorded and synthetic NMEA and NMEA 2000 logs replayed deterministically; expected alerts asserted |
| Geodesy properties | Distance, bearing, XTE, projection round trips | Property tests against GeographicLib reference values |
| Performance budgets | Frame time, cold start, memory, CPU | Pi 5 and Pi 4 hardware runners in CI; a merge fails if a budget regresses by more than 5% |
| Hardware-in-the-loop | Real serial, CAN and gateways | A bench with a Pi, a CAN HAT, a NMEA 2000 backbone and simulator sources, run nightly |
| Field trials | Real conditions | Builds on volunteer boats from the month-6 alpha, with opt-in, local-only log capture |

### Safety design rules

- The UI never shows a stale value as live. Every value shows its age once it passes its staleness threshold.
- Navigation aids and isolated dangers are never decluttered, whatever the zoom or density.
- Overscale display and missing coverage are always marked on the chart.
- Anything sent to the autopilot is off by default and watched by a watchdog; losing the input stops the output.
- The renderer degrades rather than fails: the GLES 3 path, then reduced effects, then a safe minimal chart.

### Security

Chart files, network sentences and plugins are treated as hostile. The engine runs plugins in a sandbox; native providers run as separate low-privilege processes; the remote-head API is off by default and uses pairing and TLS when on. AIS spoofing filters flag impossible jumps and duplicate identities.

### Builds and releases

One Rust workspace and reproducible builds. Targets: Windows (MSIX), macOS (notarised), Linux (Flatpak and a Raspberry Pi OS .deb for aarch64), Android (AAB) and iOS. Nightly builds from week 4, so every milestone below is a build people can run.

## Building it with Claude without drift

Drift is stopped by making the goal machine-checkable. A signed charter says what the product is, each feature has a spec and tests written before its code, decisions live in records Claude must respect, and CI enforces the quality bar on every change. Claude does most of the typing; humans own the charter, the specs, the tests’ intent and the design.

### 1. One fixed goal: the charter

A one-page `CHARTER.md` at the repository root, signed off before any feature code:

- **Who it is for:** cruising and offshore sailors on their own boats first; racing navigators second.
- **The five jobs:** plan, navigate, anchor, review, monitor the boat.
- **Principles:** map-first, offline-first, safety before features, AI proposes and the engine decides.
- **Quality bar:** the goals table in this plan, word for word.
- **Non-goals:** the list in this plan.

Every pull request names the charter job it serves; work that serves none is rejected. The charter changes only through a decision record approved by the product owner.

### 2. Specs and decisions before code

- **One spec per feature** in `/specs`: the user story, acceptance criteria written as Given / When / Then, links to the design frames for every state, and the list of tests that prove it.
- **Architecture decision records** in `/adr` for every choice in this plan. Claude reads the index first and may not change a decided item without a new record. This stops a model from quietly re-arguing settled choices.
- **Traceability:** each pull request links one spec item; the spec links its tests; CI checks the links exist.

### 3. Test-driven development with Claude

1. A human writes or approves the spec.
2. Claude, in plan mode, writes the failing tests, with no implementation yet, and opens the pull request as a draft. CI is red.
3. A human reviews the tests when something needs a decision, or at any time on the draft. **The tests are the contract**; this review is where intent is checked.
4. Claude implements in the same pull request until CI is green, then refactors. Only a green pull request is marked ready and merged.
5. A separate reviewer agent and a human review the change against the spec, the decision records and the definition of done.

**Protecting the tests.** The common failure with coding agents is editing a test until it passes. To prevent it:

- Tests are reviewed in the draft pull request that also carries the implementation, and merged with it when CI is green. They are not frozen afterwards: they change with refactors and spec changes, and a change to an existing test must be explained.
- Code owners require human approval for any test change.
- CI flags pull requests that change a test and the code it tests together.

**Measuring test strength:**

- Mutation testing (cargo-mutants) runs nightly on core crates with a minimum score, so weak tests show up.
- Property tests cover geodesy and parsers; golden-image tests cover portrayal; recorded-log replays cover alarms; snapshot tests cover data outputs.
- Coverage is reported but is not a target.

### 4. Claude Code setup in the repository

| Piece | Use here | Docs |
| --- | --- | --- |
| CLAUDE.md files | Root file: charter summary, architecture rules, build and test commands, the workflow above, the definition of done. One per crate for its invariants (“never block the render thread”, “SI units only”, “no panics in parsers”) | [Memory and CLAUDE.md](https://code.claude.com/docs/en/memory.md), [large codebases](https://code.claude.com/docs/en/large-codebases.md) |
| Skills | Repeatable workflows: feature from spec, new portrayal rule, new dashboard widget, new NMEA 2000 message, performance investigation | [Skills](https://code.claude.com/docs/en/skills.md) |
| Subagents with limited tools | Test writer (tests folder only), implementer, read-only reviewer, UI-polish reviewer that compares screenshots with design frames | [Subagents](https://code.claude.com/docs/en/sub-agents.md) |
| Hooks | Format and lint after edits; run affected tests before a task can finish; block edits to decision records, the charter and the WIT interfaces | [Hooks](https://code.claude.com/docs/en/hooks-guide.md), [enforcing steps](https://code.claude.com/docs/en/best-practices.md) |
| Plan mode | Required for any task beyond a small fix; the plan is reviewed before edits | [Common workflows](https://code.claude.com/docs/en/common-workflows.md) |
| Automated review | Claude review on every pull request with project rules, plus human review for architecture-sensitive paths | [Code review](https://code.claude.com/docs/en/code-review.md), [custom rules](https://code.claude.com/docs/en/code-review-customize.md), [GitHub Actions](https://code.claude.com/docs/en/github-actions.md) |

**Architecture checks in CI**, so structure can’t erode one change at a time:

- Crate dependency rules: heads depend only on the engine API crate; nothing depends on a head.
- New dependencies need a decision record (cargo-deny allowlist). `unsafe` code only in allowlisted crates.
- Public interface diff checks on the engine API and the WIT files (cargo-semver-checks).
- Small pull requests, one spec item each.

### 5. The polish bar: design and rendering

A proof-of-concept look comes from building screens before they are designed and promising to polish later. The plan rules that out:

- **Design system first.** Tokens and components, owned by the designer, before screens. Every screen has frames for each state: empty, loading, error, offline, night, rough weather, phone, 7" helm, desktop.
- **Steel thread at full polish by month 2.** One thin slice end to end at production quality: chart, own ship from a replayed log, status strip, one bottom sheet, night mode. It sets the bar for everything after and exposes toolkit gaps early.
- **Nothing unfinished on the main branch.** Incomplete UI stays behind feature flags, so the main build is always demo-ready.
- **Motion and latency spec.** Animation durations and easing curves are defined once and reused. The map follows the finger within one frame, and every animation holds 60 fps on a Pi 5.
- **Visual regression tests.** Screenshots of every component and screen across themes and sizes. Diffs are approved by the designer, never by Claude.
- **Frame budgets in CI.** Each render stage is traced (Tracy). Scripted pan, zoom and rotate runs on Pi hardware fail the build if 99th-percentile frame time regresses.
- **Design QA at every gate**, alongside the on-water usability sessions.
- **Writing guidelines** for labels and messages: plain words, units always shown.

### 6. Definition of done

- [ ] Spec item linked; acceptance tests written first and approved
- [ ] All tests pass; mutation score at or above the crate’s threshold
- [ ] Performance budgets met on Pi hardware
- [ ] Visual diffs approved by the designer; all states designed and built
- [ ] Accessibility checks pass (screen reader labels, text scaling)
- [ ] Decision records followed or a new one approved
- [ ] User-facing docs updated; feature flag removed when complete

### 7. Drift reviews

A two-weekly demo video of the main build against the roadmap. At each gate, a review against the charter, the goals table and the scope-change log. Anything added without a charter job or a decision record is removed or recorded.

## Next steps: the first 30 days

The first month builds the guardrails and one polished slice, not features. By day 30 the goal is written down, the repository enforces it, and the steel thread is under way at production quality.

**Week 1: fix the goal**

- [ ] Write and sign off `CHARTER.md`: users, five jobs, principles, quality bar, non-goals
- [ ] Turn the goals table into a machine-readable budgets file that CI reads
- [ ] Open decision records for the eight-week decisions (licence, UI toolkit, WIT v0, chart store, environment store, expression language, compute profiles, Wasmtime line)
- [ ] Start the licence discussion with OpenCPN maintainers and counsel
- [ ] Assign the UX designer and agree the design tool

**Week 2: make the repository enforce it**

- [ ] Cargo workspace with the crate boundaries from the architecture; pinned toolchain
- [ ] CI with format, lint, tests, dependency rules, cargo-deny, interface diff checks
- [ ] Root and per-crate CLAUDE.md, REVIEW.md, the first skills, subagents and hooks (protected paths)
- [ ] Pi 5 and Pi 4 hardware runners; first frame-time and startup benchmarks
- [ ] Spec template, decision record template, pull request template with charter job and spec link

**Weeks 3 and 4: steel thread and test harnesses**

- [ ] Design system v0: tokens, type, colour for day, dusk and night, touch sizes, core components
- [ ] Design frames for the steel-thread screen in every state and size
- [ ] Steel-thread specs and tests first: load one S-57 cell, render it with S-52 basics, own ship from a replayed NMEA log, status strip, one bottom sheet
- [ ] Golden-image harness with the first S-164 and S-64:100 cases
- [ ] Fuzzing and mutation-testing baselines for the first parsers
- [ ] Visual regression harness, with designer approval of diffs
- [ ] UI toolkit bake-off started against its criteria
- [ ] Recruit three to five boats and sailors for usability sessions

**Day-30 check:** the charter is signed, every merge passes the guardrails, the steel thread renders on a Pi 5 within budget, and its screen matches the design frames.

## 12-month technical roadmap

The chart engine starts on day 1 and runs the whole year, because every later workstream depends on it. Each gate is a build people can install, with exit criteria a machine or a usability test can check.

*Chart: A dock alpha at month 6, beta at month 9, 1.0 candidate at month 12 (roadmap · six workstreams over 12 months, four gates)*

| Gate | Month | Exit criteria |
| --- | --- | --- |
| Decisions made | 2 | Licence, UI toolkit, plugin WIT v0, chart store format and environment store layout recorded as decision records. Charter signed off; design system v0 in place; the steel-thread screen matches its design frames. A NOAA harbour ENC renders at 60 fps on a Pi 5 with S-52 day palette, depth shading and safety contour. |
| Dock alpha | 6 | Full S-52 for the S-64 scope at 90% or more pass rate; quilting across scales; NMEA 0183, NMEA 2000 and Signal K live; AIS with CPA alarms; routes, waypoints and tracks; one-step OpenCPN import. Timeline engine with tides and a first GRIB layer; customisable dashboards with templates and per-device layouts. Usable for planning and as a second display underway on desktop and Pi. |
| Beta 1 | 9 | Plan, Navigate, Anchor and Review modes; night and rough-weather modes; route check and look-ahead; S-63 and raster charts; autopilot output; full weather and climatology layers with smooth scrubbing; first native weather routing on polars and tide-aware coastal routing through channels, both checked against the chart; WASM plugin host with SDK; Android build; NMEA 2000 output of data, alerts and the active leg; the helm-display web app on at least one brand. On-water usability tests pass. |
| 1.0 candidate | 12 | Weather routing with departure planner, model comparison and ensembles; bandwidth-aware weather download; compute profiles with on-board offload; learned polars, sensor calibration and the MCP tool interface; S-101 portrayal behind a flag, tested on IHO sample data; radar and o-charts as providers; iOS and web repeater heads; LAN sync; the helm-display web app on Garmin, B&G and Raymarine; a first partner route connector; all performance budgets met on Pi 4 and Pi 5; parity scorecard against the top OpenCPN workflows. |

**What slips first if time runs short:** ensembles and the departure planner, then iOS, then S-101, then LAN sync. These are designed in from the start, so deferring them never forces rework of the core.

## Technical risks and open decisions

The biggest risk is S-52 fidelity, not the code stack: a modern UI on an inaccurate chart fails the product. That is why the renderer starts in week 1 and S-64 conformance runs in CI from month 3.

| Risk | Effect | Mitigation | Fallback |
| --- | --- | --- | --- |
| S-52 edge cases take longer than planned | Beta slips, or ships with known chart differences | Conformance harness and differential rendering from month 3; work driven by test failures | Ship with a clearly listed set of unsupported behaviours, each with a visible on-chart notice |
| Slint not ready on iOS or for accessibility | Weaker mobile heads | Measured bake-off by month 2; UI code kept thin behind a view-model layer | Switch to Flutter with flutter\_rust\_bridge and platform texture sharing |
| GPU driver quirks on Pi and low-end Android | Glitches or crashes on key hardware | Device lab in CI; GLES 3 fallback; conservative shader features | Reduced-effects path |
| Plugin authors don’t port | Missing features at beta | First-party ports of the six most-used plugins; SDK and templates by month 8 | Keep OpenCPN 5.x supported alongside the beta |
| o-charts and S-63 access | Commercial chart users can’t switch | Native provider interface defined early; engage o-charts by month 4 | Free ENC and raster only at beta |
| NMEA 2000 output safety | Wrong autopilot commands | Off by default; watchdog; replay tests | Ship output to NMEA 0183 only at first |
| Licence change contested | Rewrite stays GPL; no iOS App Store | Decide in month 1 with maintainers and counsel; write from scratch with no copied code | GPL-3.0 with an App Store exception, or Android, desktop and Pi only |
| Weather data too large for satellite links offshore | Routing and timeline unusable mid-ocean | Corridor-only requests, chosen parameters, email request builder; tested over a throttled link in CI | Coarser grids and fewer models, with lower confidence shown |
| Optimised routes trusted too much | A route through shoal water or a forecast failure | Every result goes through the vector route check; ensemble spread and forecast age shown; replay tests against archived forecasts | Results labelled as advisory until the route check passes |
| Native scope grows past 12 months | Dashboards, timeline and routing crowd out chart fidelity | Native-or-plugin rule applied at each gate; routing and ensembles start only after the timeline gate | Ship departure planning and ensembles after 1.0 |
| AI suggestions misread or over-trusted | Wrong constraints in a plan; false confidence | Models only produce structured requests the engine solves and checks; constraints shown back for confirmation; evaluation sets in CI | Keep language features behind a flag; ship learning features only |
| Automatic coastal routes in poorly charted waters | Routes over uncharted shoals | Survey quality penalised and shown; no routing outside coverage; route check at safety settings | Turn off automatic routing where survey quality is below a threshold |

### Decisions to close in the first 8 weeks

- [ ] Licence: MPL-2.0 versus staying GPL
- [ ] UI toolkit: Slint versus Flutter, from bake-off data
- [ ] Plugin WIT interface v0: sensor, waypoint, layer and panel worlds
- [ ] Compiled chart store format and versioning
- [ ] Hardware floor: confirm dropping Pi 3 and 32-bit ARM
- [x] Canboat PGN database licence for NMEA 2000 decoding: Apache-2.0 repository, residual copyright question open (ADR-0026)
- [ ] Environment store chunk layout and supported weather models
- [ ] Expression language for derived values and alarm rules (CEL or alternative)
- [ ] Dashboard layout document schema, shared with plugin widget definitions
- [ ] Default compute profile thresholds and which features count as heavy
- [ ] On-device ML runtime (candle or ONNX Runtime) and the language-model runtime
- [ ] Whether S-52 Annex A:100 is a machine-readable portrayal catalogue (decides one or two portrayal engines)
- [ ] Wasmtime release line to pin (LTS versus latest) and the patching process
