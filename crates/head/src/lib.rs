//! The app's screens, the same on every platform (SPEC-0291, ADR-0056). A platform's entry point
//! sets up the toolkit's backend and calls [`run`].

mod controller;
mod layers;
mod slider;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use chart_render::Renderer;
use controller::{Controller, Key, Modifiers, command};
use engine_api::{Area, MAX_PICTURE_PIXELS, WorldMapRead, ZoneUpdate as _};
use layers::{Clock, Layers};
use mapview::controls::{Controls, SHOWN_SECONDS};

/// The screens, in the toolkit's language. The code generated from it carries no documentation.
#[allow(missing_docs, clippy::all, clippy::pedantic)]
mod ui {
    slint::slint! {
        #[edition = "1.19"]
    import { AboutSlint, Button, Palette, ScrollView } from "std-widgets.slint";
    import { TimeSlider, Mark, Label, Band, Lane, Shade } from "slider.slint";
    export { Mark, Label, Band, Lane, Shade }
    import { Layers } from "layers.slint";

        export component Screen inherits Window {
            in property <image> map;
            in property <string> credit;
            in property <string> note;
        in property <bool> credit-shown: true;
        in property <string> version;
        in property <string> map-built;
        property <bool> menu-open;
        in property <bool> controls-shown <=> slider.controls;
        in property <string> slider-clock <=> slider.clock;
        in property <string> slider-distance <=> slider.distance;
        callback show-controls <=> slider.show-controls;
        // Whether something opened from the controls is still open.
        out property <bool> controls-in-use: menu-open || about-open || layers.open || slider.open || slider.sheet;
        in property <bool> slider-open <=> slider.open;
        in property <bool> slider-known <=> slider.known;
        in property <bool> slider-live <=> slider.live;
        in property <bool> slider-pinned <=> slider.pinned;
        in property <string> slider-now <=> slider.now;
        in property <string> slider-zone <=> slider.zone;
        in property <string> slider-view <=> slider.view;
        in property <string> slider-away <=> slider.away;
        in property <string> slider-span <=> slider.span;
        in property <[Mark]> slider-marks <=> slider.marks;
        out property <length> slider-ruler-width <=> slider.ruler-width;
        callback slider-go-live <=> slider.go-live;
        callback slider-step <=> slider.step;
        callback slider-zoom <=> slider.zoom;
        callback slider-fold <=> slider.fold;
        callback slider-pin <=> slider.pin;
        callback slider-ruler-pressed <=> slider.ruler-pressed;
        callback slider-ruler-dragged <=> slider.ruler-dragged;
        callback slider-ruler-released <=> slider.ruler-released;
        callback slider-ruler-tapped <=> slider.ruler-tapped;
        callback slider-wheeled <=> slider.wheeled;
        callback slider-pinch-started <=> slider.pinch-started;
        callback slider-pinched <=> slider.pinched;
        callback slider-ruler-settled <=> slider.ruler-settled;
        in property <[Lane]> slider-lanes <=> slider.lanes;
        in property <[Shade]> slider-shades <=> slider.shades;
        in property <[bool]> slider-offered <=> slider.offered;
        in property <[string]> slider-ways <=> slider.ways;
        in property <string> slider-place <=> slider.place;
        in property <string> slider-credits <=> slider.credits;
        in property <int> slider-credit-lines <=> slider.credit-lines;
        in property <length> slider-gutter <=> slider.gutter;
        in-out property <bool> slider-sheet <=> slider.sheet;
        callback slider-lane-toggled <=> slider.lane-toggled;
        callback slider-lane-redrawn <=> slider.lane-redrawn;
        callback slider-resized();
        property <bool> about-open;
        in-out property <bool> layers-open <=> layers.open;
        in-out property <bool> layer-zones <=> layers.zones;
        in-out property <bool> layer-light <=> layers.light;
        in property <string> layer-note <=> layers.note;
        in property <string> layer-credit;
        in property <[string]> layer-card <=> layers.card;
        in property <bool> layer-can-set-clock <=> layers.can-set-clock;
        callback layer-toggled <=> layers.toggled;
        callback layer-set-clock <=> layers.set-clock;
        callback layer-close-card <=> layers.close-card;
            callback pressed(length, length);
            callback dragged(length, length);
            callback released();
            callback held();
            callback pinch-ended();
            // A finger that may be resting, and the moment after a pinch.
            property <bool> holding;
            property <bool> settling;
            Timer {
                interval: 600ms;
                running: root.holding;
                triggered => {
                    root.holding = false;
                    root.held();
                }
            }
            Timer {
                interval: 400ms;
                running: root.settling;
                triggered => {
                    root.settling = false;
                    root.pinch-ended();
                }
            }
            callback wheeled(length, length, length);
            // With the twist that the gesture begins at, in degrees.
            callback pinch-started(float);
            callback pinched(float, float, length, length);
            // The true direction that is up on the screen, in degrees.
            in property <float> bearing;
            callback north-up();
            // Whether the key was one of the map's.
            callback key(string, bool, bool, bool, bool) -> bool;
            forward-focus: keys;
            changed about-open => {
                if (!root.about-open) { keys.focus(); }
            }
            changed layers-open => {
                if (!root.layers-open) { keys.focus(); }
            }
            keys := FocusScope {
                width: 0;
                height: 0;
                key-pressed(event) => {
                    if (!root.about-open && root.key(event.text, event.modifiers.shift,
                            event.modifiers.alt, event.modifiers.control, event.modifiers.meta)) {
                        return accept;
                    }
                    reject
                }
            }

            preferred-width: 1000px;
            preferred-height: 700px;
            background: #aad3df;

            Image {
                width: 100%;
                height: 100%;
                source: root.map;
            }
            ScaleRotateGestureHandler {
                started => {
                    root.holding = false;
                    root.settling = false;
                    root.pinch-started(self.rotation / 1deg);
                }
                ended => { root.settling = true; }
                cancelled => { root.settling = true; }
                updated => { root.pinched(self.scale, self.rotation / 1deg, self.center.x, self.center.y); }
                TouchArea {
                    pointer-event(event) => {
                        if (event.kind == PointerEventKind.down) {
                            // The keys come back to the map from whatever had them.
                            keys.focus();
                            root.pressed(self.mouse-x, self.mouse-y);
                            // A right click asks at once what a finger asks by resting.
                            if (event.button == PointerEventButton.right) {
                                root.held();
                            } else {
                                root.holding = true;
                            }
                        } else if (event.kind == PointerEventKind.up || event.kind == PointerEventKind.cancel) {
                            root.holding = false;
                            root.released();
                        }
                    }
                    moved => { root.dragged(self.mouse-x, self.mouse-y); }
                    scroll-event(event) => {
                        root.wheeled(event.delta-y, self.mouse-x, self.mouse-y);
                        accept
                    }
                }
            }
            // Texts stay clear of what a phone lays over the window: its bars and its cutout.
            if root.credit-shown: Text {
                x: root.safe-area-insets.left + 4px;
                y: parent.height - self.height - slider.cover - 4px;
                width: parent.width - root.safe-area-insets.left - root.safe-area-insets.right - 8px;
                text: root.credit;
                wrap: word-wrap;
                horizontal-alignment: right;
                font-size: 10px;
                color: #282828;
            }
            Text {
                x: root.safe-area-insets.left + 4px;
                y: root.safe-area-insets.top + 64px;
                text: root.note;
                color: #282828;
            }

            slider := TimeSlider {
                width: 100%;
                height: 100%;
                narrow: root.width < 900px;
                inset-left: root.safe-area-insets.left;
                inset-right: root.safe-area-insets.right;
                inset-bottom: root.safe-area-insets.bottom;
                changed ruler-width => { root.slider-resized(); }
            }
            // The frame that says the window is not looking at now.
            if !slider.live: Rectangle {
                border-width: 4px;
                border-color: #b36b00;
            }

            // Says that north is not up, and puts it back.
            if root.bearing != 0: compass := Rectangle {
                // Beside the menu button, where no panel lies over it.
                x: root.safe-area-insets.left + 64px;
                y: root.safe-area-insets.top + 8px;
                width: 48px;
                height: 48px;
                border-radius: 24px;
                background: Palette.background;
                // The needle's half to north is red. North lies as far anticlockwise of up as
                // the bearing is clockwise of north.
                property <float> east: -Math.sin(root.bearing * 1deg);
                property <float> north: Math.cos(root.bearing * 1deg);
                for half in [
                    { way: 1.0, colour: #c0392b },
                    { way: -1.0, colour: #8a8a8a },
                ]: Path {
                    viewbox-width: 48;
                    viewbox-height: 48;
                    fill: half.colour;
                    MoveTo {
                        x: 24 + half.way * compass.east * 18;
                        y: 24 - half.way * compass.north * 18;
                    }
                    LineTo {
                        x: 24 + compass.north * 6;
                        y: 24 + compass.east * 6;
                    }
                    LineTo {
                        x: 24 - compass.north * 6;
                        y: 24 - compass.east * 6;
                    }
                    Close { }
                }
                accessible-role: button;
                accessible-label: "North up";
                accessible-action-default => { root.north-up(); }
                TouchArea {
                    clicked => { root.north-up(); }
                }
            }

            layers := Layers {
                width: 100%;
                height: 100%;
                narrow: root.width < 900px;
                inset-left: root.safe-area-insets.left;
                inset-right: root.safe-area-insets.right;
                inset-top: root.safe-area-insets.top;
                inset-bottom: root.safe-area-insets.bottom;
            }

            // A tap beside the open menu closes it, and does not move the map.
            if root.menu-open: TouchArea {
                clicked => { root.menu-open = false; }
            }
            if slider.controls || root.menu-open: Rectangle {
                x: root.safe-area-insets.left + 8px;
                y: root.safe-area-insets.top + 8px;
                width: 48px;
                height: 48px;
                border-radius: 24px;
                background: Palette.background;
                for line in 3: Rectangle {
                    x: 14px;
                    y: 17px + line * 6px;
                    width: 20px;
                    height: 2px;
                    background: Palette.foreground;
                }
                TouchArea {
                    clicked => { root.menu-open = !root.menu-open; }
                }
            }
            if root.menu-open: Rectangle {
                x: root.safe-area-insets.left + 8px;
                y: root.safe-area-insets.top + 60px;
                width: 160px;
                height: 96px;
                border-radius: 4px;
                background: Palette.background;
                for entry[index] in ["Layers", "About"]: Rectangle {
                    y: index * 48px;
                    height: 48px;
                    Text {
                        x: 16px;
                        text: entry;
                        color: Palette.foreground;
                        vertical-alignment: center;
                        height: 100%;
                    }
                    TouchArea {
                        clicked => {
                            root.menu-open = false;
                            if (index == 0) {
                                root.layers-open = true;
                            } else {
                                root.about-open = true;
                            }
                        }
                    }
                }
            }
            if root.about-open: Rectangle {
                background: Palette.background;
                // Nothing under this screen is reached.
                TouchArea {
                    scroll-event(event) => { accept }
                }
                ScaleRotateGestureHandler { }
                VerticalLayout {
                    padding-left: root.safe-area-insets.left + 16px;
                    padding-right: root.safe-area-insets.right + 16px;
                    padding-top: root.safe-area-insets.top + 16px;
                    padding-bottom: root.safe-area-insets.bottom + 16px;
                    spacing: 16px;
                    Text {
                        text: "About";
                        font-size: 22px;
                    }
                    ScrollView {
                        VerticalLayout {
                            spacing: 20px;
                            alignment: start;
                            VerticalLayout {
                                spacing: 4px;
                                Text {
                                    text: "Chartplotter";
                                    font-size: 18px;
                                    font-weight: 700;
                                }
                                Text {
                                    text: root.version;
                                    wrap: word-wrap;
                                }
                                Text {
                                    text: "Early development. Not for navigation.";
                                    wrap: word-wrap;
                                }
                            }
                            VerticalLayout {
                                spacing: 4px;
                                Text {
                                    text: "World map";
                                    font-weight: 700;
                                }
                                if root.map-built != "": Text {
                                    text: "Built " + root.map-built;
                                }
                                Text {
                                    text: root.credit == "" ? root.note : root.credit;
                                    wrap: word-wrap;
                                }
                            }
                            if root.layer-credit != "": VerticalLayout {
                                spacing: 4px;
                                Text {
                                    text: "Time zone map";
                                    font-weight: 700;
                                }
                                Text {
                                    text: root.layer-credit;
                                    wrap: word-wrap;
                                }
                            }
                            VerticalLayout {
                                spacing: 4px;
                                Text {
                                    text: "Licences";
                                    font-weight: 700;
                                }
                                Text {
                                    text: "This app: Mozilla Public License 2.0. Its screens are made with Slint.";
                                    wrap: word-wrap;
                                }
                                HorizontalLayout {
                                    alignment: start;
                                    AboutSlint {
                                        width: 140px;
                                        height: self.min-height;
                                    }
                                }
                            }
                        }
                    }
                    Button {
                        text: "Close";
                        clicked => { root.about-open = false; }
                    }
                }
            }
        }
    }
}
use slint::ComponentHandle as _;
use ui::Screen;

/// How long the map or the view time must rest before the layers are read anew.
const REST: std::time::Duration = std::time::Duration::from_millis(250);

/// The logical pixels a wheel reports for one notch.
const NOTCH: f64 = 60.0;

/// How long the credit stays over the map when nothing is touched.
const CREDIT_TIME: std::time::Duration = std::time::Duration::from_secs(5);

struct App {
    controller: Controller,
    controls: Controls,
    layers: Layers,
    /// The instant that the slider shows.
    viewed: Option<i64>,
    renderer: Option<Renderer>,
    /// Whether the map has changed since it was last drawn.
    stale: bool,
}

/// Draws the map for the window as it is now, when something has changed.
fn draw(app: &mut App, screen: &Screen, map: &impl WorldMapRead) {
    let window = screen.window();
    let size = window.size();
    let resized = app.controller.resize(
        size.width.clamp(1, MAX_PICTURE_PIXELS),
        size.height.clamp(1, MAX_PICTURE_PIXELS),
    );
    let Some(renderer) = &app.renderer else {
        return;
    };
    if !(resized || app.stale) {
        return;
    }
    app.stale = false;
    let scale = f64::from(window.scale_factor());
    let mut frame = app.controller.frame(map, scale);
    let camera = &app.controller.view.camera;
    screen.set_layer_note(app.layers.note(camera).into());
    screen.set_layer_credit(app.layers.credit().into());
    if let Some(picture) = &mut frame.picture {
        app.layers.draw(picture, camera, scale);
        let image = renderer
            .texture(picture)
            .map_err(|error| error.to_string())
            .and_then(|texture| slint::Image::try_from(texture).map_err(|error| error.to_string()));
        match image {
            Ok(image) => screen.set_map(image),
            Err(error) => frame.note = error,
        }
    }
    screen.set_credit(frame.credit.into());
    screen.set_note(frame.note.into());
}

/// A key as the map knows it; none for one it has no use for.
fn key(text: &str) -> Option<Key> {
    let mut characters = text.chars();
    let (Some(character), None) = (characters.next(), characters.next()) else {
        return None;
    };
    let is = |key: slint::platform::Key| character == char::from(key);
    Some(if is(slint::platform::Key::LeftArrow) {
        Key::Left
    } else if is(slint::platform::Key::RightArrow) {
        Key::Right
    } else if is(slint::platform::Key::UpArrow) {
        Key::Up
    } else {
        Key::Char(character)
    })
}

/// Reads the layers for what the screen shows, and shows their card.
fn read_layers(app: &mut App, screen: &Screen) {
    let area = app.controller.view.camera.area();
    if app.layers.read(&area, app.viewed) {
        app.stale = true;
        screen.window().request_redraw();
    }
    let card = app.layers.card();
    screen.set_layer_can_set_clock(card.zone.is_some());
    let lines: Vec<slint::SharedString> = card.lines.into_iter().map(Into::into).collect();
    screen.set_layer_card(slint::ModelRc::new(slint::VecModel::from(lines)));
}

/// Takes the controls away once they have been there a while with nothing of theirs open. Each
/// call starts the while again.
fn controls_rest(screen: &Screen, app: &Rc<RefCell<App>>) -> Rc<dyn Fn()> {
    let timer = Rc::new(slint::Timer::default());
    let (weak, app) = (screen.as_weak(), app.clone());
    Rc::new(move || {
        let (weak, app) = (weak.clone(), app.clone());
        let period = std::time::Duration::from_secs(SHOWN_SECONDS);
        // Repeated, so that controls kept by something open leave once it closes.
        timer.start(slint::TimerMode::Repeated, period, move || {
            let Some(screen) = weak.upgrade() else { return };
            let mut app = app.borrow_mut();
            app.controls.rest(screen.get_controls_in_use());
            screen.set_controls_shown(app.controls.shown());
        });
    })
}

/// The day the world map was built; empty when there is none to read.
fn map_built(map: &impl WorldMapRead) -> String {
    let anywhere = Area {
        south: 0.0,
        north: 0.0,
        west: 0.0,
        east: 0.0,
    };
    match map.world_map(&anywhere, 0) {
        Ok(Some(map)) => map.made,
        _ => String::new(),
    }
}

/// Shows the map of a data directory until the window is closed. `bundled` is the world map that
/// came with the app; none means the one beside the program. The toolkit's backend must render
/// with wgpu.
///
/// # Errors
///
/// The window cannot be opened, or the backend does not render with wgpu.
pub fn run(data: &Path, bundled: Option<&Path>) -> Result<(), Box<dyn std::error::Error>> {
    let map = engine::world_map(data, bundled);
    let screen = Screen::new()?;
    screen.set_version(
        format!(
            "Version {} (build {})",
            env!("CARGO_PKG_VERSION"),
            env!("APP_COMMIT")
        )
        .into(),
    );
    screen.set_map_built(map_built(&map).into());
    // A new installation has no data directory yet, and the local time is read from one.
    let _ = std::fs::create_dir_all(data);
    let clock = engine::local_times(data)
        .ok()
        .map(|times| Clock(Rc::new(times)));
    let app = Rc::new(RefCell::new(App {
        controller: Controller::new(),
        controls: Controls::new(),
        layers: Layers::new(data, clock.clone()),
        viewed: None,
        renderer: None,
        stale: true,
    }));

    let weak = screen.as_weak();
    let shared = app.clone();
    screen
        .window()
        .set_rendering_notifier(move |state, api| {
            let Some(screen) = weak.upgrade() else {
                return;
            };
            let mut app = shared.borrow_mut();
            match state {
                slint::RenderingState::RenderingSetup => {
                    if let slint::GraphicsAPI::WGPU30 { device, queue, .. } = api {
                        app.renderer = Some(Renderer::with_device(device.clone(), queue.clone()));
                        app.stale = true;
                        screen.window().request_redraw();
                    }
                }
                slint::RenderingState::BeforeRendering => draw(&mut app, &screen, &map),
                slint::RenderingState::RenderingTeardown => app.renderer = None,
                _ => {}
            }
        })
        .map_err(|error| format!("the window cannot show the map: {error}"))?;

    // The layers are read once the map or the view time has rested.
    let rest = Rc::new(slint::Timer::default());
    let settle: Rc<dyn Fn()> = {
        let (weak, app) = (screen.as_weak(), app.clone());
        Rc::new(move || {
            let (weak, app) = (weak.clone(), app.clone());
            rest.start(slint::TimerMode::SingleShot, REST, move || {
                if let Some(screen) = weak.upgrade() {
                    read_layers(&mut app.borrow_mut(), &screen);
                }
            });
        })
    };
    let viewed: Rc<dyn Fn(Option<i64>)> = {
        let (app, settle) = (app.clone(), settle.clone());
        Rc::new(move |at| {
            // The slider is also shown while an input of the map is under way.
            if let Ok(mut app) = app.try_borrow_mut()
                && app.viewed != at
            {
                app.viewed = at;
                settle();
            }
        })
    };
    let slider = slider::wire(&screen, data, clock.clone(), viewed);
    let looker = slider.looker();
    looker(app.borrow().controller.middle());

    // Each input changes the map and asks for a frame, which draws it.
    let input = || {
        let (weak, app, looker) = (screen.as_weak(), app.clone(), looker.clone());
        let settle = settle.clone();
        move |change: &dyn Fn(&mut Controller, f64)| {
            let Some(screen) = weak.upgrade() else {
                return;
            };
            let mut app = app.borrow_mut();
            change(
                &mut app.controller,
                f64::from(screen.window().scale_factor()),
            );
            app.stale = true;
            looker(app.controller.middle());
            settle();
            // Here and not while a frame is drawn: what a frame shows is settled by then.
            screen.set_credit_shown(app.controller.credit_shown);
            #[allow(clippy::cast_possible_truncation)]
            screen.set_bearing(app.controller.bearing() as f32);
            screen.window().request_redraw();
        }
    };
    let rest_controls = controls_rest(&screen, &app);
    rest_controls();
    let (weak, shared, again) = (screen.as_weak(), app.clone(), rest_controls.clone());
    screen.on_show_controls(move || {
        let Some(screen) = weak.upgrade() else { return };
        shared.borrow_mut().controls.show();
        screen.set_controls_shown(true);
        again();
    });
    let pixels = |x: f32, y: f32, scale: f64| (f64::from(x) * scale, f64::from(y) * scale);
    let on = input();
    screen.on_pressed(move |x, y| on(&|map, scale| map.press(pixels(x, y, scale))));
    let on = input();
    screen.on_dragged(move |x, y| on(&|map, scale| map.drag(pixels(x, y, scale))));
    let tapped = Rc::new(std::cell::Cell::new(None));
    let (tap, on_map) = (tapped.clone(), input());
    let resting = tapped.clone();
    let (weak, shared) = (screen.as_weak(), app.clone());
    let rest_of_release = rest_controls.clone();
    screen.on_released(move || {
        on_map(&|map, _| tap.set(map.release()));
        let Some(screen) = weak.upgrade() else { return };
        let mut app = shared.borrow_mut();
        // A tap puts the card away; with none, it brings the controls or takes them away.
        if tapped.take().is_some() {
            if app.layers.card_open() {
                app.layers.tap(None);
                read_layers(&mut app, &screen);
            } else {
                app.controls.tap();
                let shown = app.controls.shown();
                drop(app);
                screen.set_controls_shown(shown);
                if shown {
                    rest_of_release();
                } else if screen.get_slider_open() && !screen.get_slider_pinned() {
                    screen.invoke_slider_fold(true);
                }
            }
        }
    });
    let (weak, shared, on_map) = (screen.as_weak(), app.clone(), input());
    screen.on_held(move || {
        on_map(&|map, _| resting.set(map.hold()));
        let Some(screen) = weak.upgrade() else { return };
        let mut app = shared.borrow_mut();
        if let Some(at) = resting.take()
            && (app.layers.zones || app.layers.light)
        {
            let place = app.controller.view.camera.position(at);
            app.layers.tap(place);
            read_layers(&mut app, &screen);
        }
    });
    let (weak, shared) = (screen.as_weak(), app.clone());
    screen.on_layer_toggled(move || {
        let Some(screen) = weak.upgrade() else { return };
        let mut app = shared.borrow_mut();
        app.layers.zones = screen.get_layer_zones();
        app.layers.light = screen.get_layer_light();
        app.stale = true;
        read_layers(&mut app, &screen);
        screen.window().request_redraw();
    });
    let (weak, shared) = (screen.as_weak(), app.clone());
    screen.on_layer_close_card(move || {
        let Some(screen) = weak.upgrade() else { return };
        let mut app = shared.borrow_mut();
        app.layers.tap(None);
        read_layers(&mut app, &screen);
    });
    let (weak, shared, zone_changed) = (screen.as_weak(), app.clone(), slider.zone_changed());
    screen.on_layer_set_clock(move || {
        let Some(screen) = weak.upgrade() else { return };
        let zone = shared.borrow().layers.card().zone;
        let (Some(zone), Some(clock)) = (zone, &clock) else {
            return;
        };
        if let Err(why) = clock.set_display_zone(&zone) {
            screen.set_layer_note(why.into());
            return;
        }
        zone_changed();
        let mut app = shared.borrow_mut();
        app.stale = true;
        read_layers(&mut app, &screen);
        screen.window().request_redraw();
    });
    let on = input();
    screen.on_wheeled(move |delta, x, y| {
        on(&|map, scale| map.wheel(f64::from(delta) / NOTCH, pixels(x, y, scale)));
    });
    let on = input();
    screen.on_pinch_started(move |twist| {
        on(&|map, _| {
            map.pinch_start();
            map.twist_from(f64::from(twist));
        });
    });
    let on = input();
    screen.on_pinch_ended(move || on(&|map, _| map.pinch_end()));
    let on = input();
    screen.on_pinched(move |factor, twist, x, y| {
        on(&|map, scale| {
            map.pinch(f64::from(factor), pixels(x, y, scale));
            map.twist(f64::from(twist), pixels(x, y, scale));
        });
    });
    let on = input();
    screen.on_north_up(move || on(&|map, _| map.north_up()));
    let on = input();
    screen.on_key(
        move |text: slint::SharedString, shift, alt, control, meta| {
            let held = Modifiers {
                shift,
                alt,
                control,
                meta,
            };
            let apple = cfg!(target_vendor = "apple");
            let Some(command) = key(&text).and_then(|key| command(key, held, apple)) else {
                return false;
            };
            on(&|map, _| map.run(command));
            true
        },
    );

    let on = input();
    slint::Timer::single_shot(CREDIT_TIME, move || on(&|map, _| map.hide_credit()));

    screen.run()?;
    Ok(())
}
