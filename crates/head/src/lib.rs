//! The app's screens, the same on every platform (SPEC-0291, ADR-0056). A platform's entry point
//! sets up the toolkit's backend and calls [`run`].

mod controller;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use chart_render::Renderer;
use controller::Controller;
use engine_api::{MAX_PICTURE_PIXELS, WorldMapRead};

/// The screens, in the toolkit's language. The code generated from it carries no documentation.
#[allow(missing_docs, clippy::all, clippy::pedantic)]
mod ui {
    slint::slint! {
        #[edition = "1.19"]
        export component Screen inherits Window {
            in property <image> map;
            in property <string> credit;
            in property <string> note;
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
            Text {
                x: root.safe-area-insets.left + 4px;
                y: parent.height - self.height - root.safe-area-insets.bottom - 4px;
                width: parent.width - root.safe-area-insets.left - root.safe-area-insets.right - 8px;
                text: root.credit;
                wrap: word-wrap;
                horizontal-alignment: right;
                font-size: 10px;
                color: #282828;
            }
            Text {
                x: root.safe-area-insets.left + 4px;
                y: root.safe-area-insets.top + 4px;
                text: root.note;
                color: #282828;
            }
        }
    }
}
use slint::ComponentHandle as _;
use ui::Screen;

/// The logical pixels a wheel reports for one notch.
const NOTCH: f64 = 60.0;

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

    // Each input changes the map and asks for a frame, which draws it.
    let input = || {
        let (weak, app) = (screen.as_weak(), app.clone());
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

    screen.run()?;
    Ok(())
}
