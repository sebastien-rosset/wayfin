//! The app's screens, the same on every platform (SPEC-0291, ADR-0056). A platform's entry point
//! sets up the toolkit's backend and calls [`run`].

mod controller;
mod slider;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use chart_render::Renderer;
use controller::Controller;
use engine_api::{Area, MAX_PICTURE_PIXELS, WorldMapRead};

/// The screens, in the toolkit's language. The code generated from it carries no documentation.
#[allow(missing_docs, clippy::all, clippy::pedantic)]
mod ui {
    slint::slint! {
        #[edition = "1.19"]
    import { AboutSlint, Button, Palette, ScrollView } from "std-widgets.slint";
    import { TimeSlider, Mark, Label, Band, Lane, Shade } from "slider.slint";
    export { Mark, Label, Band, Lane, Shade }

        export component Screen inherits Window {
            in property <image> map;
            in property <string> credit;
            in property <string> note;
        in property <bool> credit-shown: true;
        in property <string> version;
        in property <string> map-built;
        property <bool> menu-open;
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
            callback pressed(length, length);
            callback dragged(length, length);
            callback released();
            callback wheeled(length, length, length);
            callback pinch-started();
            callback pinched(float, length, length);

            preferred-width: 1000px;
            preferred-height: 700px;
            background: #aad3df;

            Image {
                width: 100%;
                height: 100%;
                source: root.map;
            }
            ScaleRotateGestureHandler {
                started => { root.pinch-started(); }
                updated => { root.pinched(self.scale, self.center.x, self.center.y); }
                TouchArea {
                    pointer-event(event) => {
                        if (event.kind == PointerEventKind.down) {
                            root.pressed(self.mouse-x, self.mouse-y);
                        } else if (event.kind == PointerEventKind.up || event.kind == PointerEventKind.cancel) {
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

            // A tap beside the open menu closes it, and does not move the map.
            if root.menu-open: TouchArea {
                clicked => { root.menu-open = false; }
            }
            Rectangle {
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
                height: 48px;
                border-radius: 4px;
                background: Palette.background;
                Text {
                    x: 16px;
                    text: "About";
                    color: Palette.foreground;
                    vertical-alignment: center;
                    height: 100%;
                }
                TouchArea {
                    clicked => {
                        root.menu-open = false;
                        root.about-open = true;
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

/// The logical pixels a wheel reports for one notch.
const NOTCH: f64 = 60.0;

/// How long the credit stays over the map when nothing is touched.
const CREDIT_TIME: std::time::Duration = std::time::Duration::from_secs(5);

struct App {
    controller: Controller,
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
    let mut frame = app.controller.frame(map, f64::from(window.scale_factor()));
    if let Some(picture) = &frame.picture {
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
    let app = Rc::new(RefCell::new(App {
        controller: Controller::new(),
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

    let slider = slider::wire(&screen, data);
    let looker = slider.looker();
    looker(app.borrow().controller.middle());

    // Each input changes the map and asks for a frame, which draws it.
    let input = || {
        let (weak, app, looker) = (screen.as_weak(), app.clone(), looker.clone());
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
            // Here and not while a frame is drawn: what a frame shows is settled by then.
            screen.set_credit_shown(app.controller.credit_shown);
            screen.window().request_redraw();
        }
    };
    let pixels = |x: f32, y: f32, scale: f64| (f64::from(x) * scale, f64::from(y) * scale);
    let on = input();
    screen.on_pressed(move |x, y| on(&|map, scale| map.press(pixels(x, y, scale))));
    let on = input();
    screen.on_dragged(move |x, y| on(&|map, scale| map.drag(pixels(x, y, scale))));
    let on = input();
    screen.on_released(move || on(&|map, _| map.release()));
    let on = input();
    screen.on_wheeled(move |delta, x, y| {
        on(&|map, scale| map.wheel(f64::from(delta) / NOTCH, pixels(x, y, scale)));
    });
    let on = input();
    screen.on_pinch_started(move || on(&|map, _| map.pinch_start()));
    let on = input();
    screen.on_pinched(move |factor, x, y| {
        on(&|map, scale| map.pinch(f64::from(factor), pixels(x, y, scale)));
    });

    let on = input();
    slint::Timer::single_shot(CREDIT_TIME, move || on(&|map, _| map.hide_credit()));

    screen.run()?;
    Ok(())
}
