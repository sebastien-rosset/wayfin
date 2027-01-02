//! SPEC-0291, criteria 1 to 3.

#![allow(clippy::unwrap_used)]

use engine_api::{Area, Position, WorldMap, WorldMapError, WorldMapRead};

use super::Controller;

struct Map(Result<bool, ()>);

impl WorldMapRead for Map {
    fn world_map(&self, _: &Area, _: u8) -> Result<Option<WorldMap>, WorldMapError> {
        match self.0 {
            Ok(installed) => Ok(installed.then(|| WorldMap {
                credit: "credit".to_owned(),
                ..WorldMap::default()
            })),
            Err(()) => Err(WorldMapError::Unreadable("cut short".to_owned())),
        }
    }
}

fn origin() -> Position {
    Position::from_degrees(0.0, 0.0).unwrap()
}

fn place(controller: &Controller) -> (f64, f64) {
    controller.view.camera.screen(origin())
}

fn zoomed() -> Controller {
    let mut controller = Controller::new();
    controller.resize(1000, 1000);
    controller.wheel(4.0, (500.0, 500.0));
    controller
}

/// Criterion 1.
#[test]
fn the_frame_says_the_credit_or_why_there_is_no_map() {
    let mut controller = zoomed();
    let frame = controller.frame(&Map(Ok(true)), 1.0);
    assert_eq!((frame.credit.as_str(), frame.note.as_str()), ("credit", ""));
    assert_eq!(frame.picture.unwrap().width, 1000);
    let frame = Controller::new().frame(&Map(Ok(false)), 1.0);
    assert_eq!(frame.note, "No world map is installed");
    assert_eq!(frame.credit, "");
    let frame = Controller::new().frame(&Map(Err(())), 1.0);
    assert_eq!(frame.note, "the world map cannot be read: cut short");
    assert!(frame.picture.is_none());
}

/// Criterion 2.
#[test]
fn a_drag_and_a_wheel_move_the_map() {
    let mut controller = zoomed();
    let size = controller.view.camera.size();
    let before = place(&controller);
    // A move with nothing pressed is the pointer passing over.
    controller.drag((10.0, 10.0));
    assert_eq!(place(&controller), before);
    controller.press((100.0, 100.0));
    controller.drag((130.0, 110.0));
    controller.drag((140.0, 100.0));
    let after = place(&controller);
    assert!((after.0 - before.0 - 40.0).abs() < 1e-6 && (after.1 - before.1).abs() < 1e-6);
    controller.release();
    controller.drag((900.0, 900.0));
    assert_eq!(place(&controller), after);
    controller.wheel(1.0, after);
    assert!(controller.view.camera.size() > size);
    let now = place(&controller);
    assert!((now.0 - after.0).abs() < 1e-6 && (now.1 - after.1).abs() < 1e-6);
}

/// Criterion 2.
#[test]
fn a_pinch_zooms_by_the_change_of_the_fingers_and_follows_them() {
    // The fingers go to 1.5 and then 2 times as far apart, as each kind of toolkit report.
    for (compounded, reports) in [(true, [1.5, 2.25]), (false, [1.5, 2.0])] {
        let mut controller = zoomed();
        controller.compounded = compounded;
        let size = controller.view.camera.size();
        controller.press((500.0, 500.0));
        controller.pinch_start();
        controller.pinch(reports[0], (500.0, 500.0));
        controller.pinch(reports[1], (520.0, 500.0));
        assert!((controller.view.camera.size() / size - 2.0).abs() < 1e-9);
        assert!((place(&controller).0 - 520.0).abs() < 1e-6);
        // The finger that began the drag moves no more.
        controller.drag((800.0, 800.0));
        assert!((place(&controller).0 - 520.0).abs() < 1e-6);
    }
}

/// Criterion 4.
#[test]
fn the_credit_folds_away_at_the_first_touch_or_when_told() {
    let touches: [fn(&mut Controller); 3] = [
        |map| map.press((1.0, 1.0)),
        |map| map.wheel(1.0, (1.0, 1.0)),
        Controller::pinch_start,
    ];
    for touch in touches {
        let mut controller = Controller::new();
        controller.resize(1000, 1000);
        assert!(controller.credit_shown);
        touch(&mut controller);
        assert!(!controller.credit_shown);
    }
    let mut controller = Controller::new();
    controller.hide_credit();
    assert!(!controller.credit_shown);
}

/// Criterion 3.
#[test]
fn a_new_size_keeps_the_middle() {
    let mut controller = zoomed();
    // Away from where a new map starts.
    controller.press((0.0, 0.0));
    controller.drag((300.0, 100.0));
    let middle = controller.view.camera.position((500.0, 500.0)).unwrap();
    assert!(!controller.resize(1000, 1000));
    assert!(controller.resize(600, 800));
    let at = controller.view.camera.screen(middle);
    assert!(
        (at.0 - 300.0).abs() < 1e-6 && (at.1 - 400.0).abs() < 1e-6,
        "{at:?}"
    );
}

/// SPEC-0318, criteria 9 and 10: only a finger that rests is a hold, and no finger of a pinch is
/// a tap or a hold.
#[test]
fn only_a_resting_finger_holds_and_a_pinch_neither_taps_nor_holds() {
    let mut controller = zoomed();
    controller.press((100.0, 100.0));
    assert_eq!(controller.hold(), Some((100.0, 100.0)));
    // What was a hold is no tap when the finger leaves.
    assert_eq!(controller.release(), None);
    controller.press((100.0, 100.0));
    controller.drag((100.0, 150.0));
    assert_eq!(controller.hold(), None);
    controller.release();

    controller.press((100.0, 100.0));
    controller.pinch_start();
    assert_eq!(controller.hold(), None);
    // The toolkit may press again for a finger that stays, or for the other one.
    controller.press((200.0, 200.0));
    assert_eq!(controller.hold(), None);
    controller.press((200.0, 200.0));
    assert_eq!(controller.release(), None);
    controller.pinch_end();
    controller.press((300.0, 300.0));
    assert_eq!(controller.release(), Some((300.0, 300.0)));
}

mod turning;
