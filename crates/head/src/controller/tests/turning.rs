//! SPEC-0320, criteria 3 and 4.

use super::super::{Command, Key, Modifiers, command};
use super::{place, zoomed};

const MIDDLE: (f64, f64) = (500.0, 500.0);

/// Criterion 3.
#[test]
fn a_twist_turns_the_map_only_once_it_is_meant() {
    let mut controller = zoomed();
    controller.pinch_start();
    controller.twist(9.0, MIDDLE);
    assert_eq!(controller.bearing(), 0.0);
    // The turn starts where the map is, with no jump.
    controller.twist(12.0, MIDDLE);
    assert_eq!(controller.bearing(), 0.0);
    controller.twist(42.0, MIDDLE);
    assert!((controller.bearing() - 330.0).abs() < 1e-9);
    controller.twist(f64::NAN, MIDDLE);
    assert!((controller.bearing() - 330.0).abs() < 1e-9);
    controller.pinch_end();
    assert!((controller.bearing() - 330.0).abs() < 1e-9);
}

/// Criterion 3.
#[test]
fn a_gesture_that_ends_near_north_ends_north_up() {
    let mut controller = zoomed();
    controller.pinch_start();
    controller.twist(15.0, MIDDLE);
    controller.twist(19.0, MIDDLE);
    assert!(controller.bearing() > 0.0);
    controller.pinch_end();
    assert_eq!(controller.bearing(), 0.0);
    // A pinch that did not turn the map leaves its bearing alone.
    controller.run(Command::Clockwise);
    controller.view.camera.turn(12.0, MIDDLE);
    let before = controller.bearing();
    controller.pinch_start();
    controller.twist(3.0, MIDDLE);
    controller.pinch_end();
    assert_eq!(controller.bearing(), before);
}

/// Criterion 3.
#[test]
fn a_twist_is_measured_from_where_its_gesture_begins() {
    let mut controller = zoomed();
    controller.pinch_start();
    // Left over from the gesture before.
    controller.twist_from(40.0);
    controller.twist(45.0, MIDDLE);
    assert_eq!(controller.bearing(), 0.0);
    controller.twist(52.0, MIDDLE);
    controller.twist(62.0, MIDDLE);
    assert!((controller.bearing() - 350.0).abs() < 1e-9);
}

/// Criterion 3.
#[test]
fn a_gesture_that_follows_at_once_still_leaves_north_up() {
    let mut controller = zoomed();
    controller.pinch_start();
    controller.twist(11.0, MIDDLE);
    controller.twist(13.0, MIDDLE);
    assert!(controller.bearing() > 0.0);
    controller.pinch_start();
    assert_eq!(controller.bearing(), 0.0);
}

/// Criterion 4.
#[test]
fn the_keys_of_each_system_turn_and_zoom_the_map() {
    let plain = Modifiers::default();
    let shift = Modifiers {
        shift: true,
        ..plain
    };
    let alt = Modifiers { alt: true, ..plain };
    // On Apple's systems the toolkit calls Command `control`.
    let primary = Modifiers {
        control: true,
        ..plain
    };
    let north = Modifiers {
        shift: true,
        control: true,
        ..plain
    };
    for (apple, turn, other) in [(true, alt, shift), (false, shift, alt)] {
        assert_eq!(command(Key::Right, turn, apple), Some(Command::Clockwise));
        assert_eq!(
            command(Key::Left, turn, apple),
            Some(Command::Anticlockwise)
        );
        assert_eq!(command(Key::Right, other, apple), None);
        assert_eq!(command(Key::Right, plain, apple), None);
        for letter in ['n', 'N'] {
            assert_eq!(
                command(Key::Char(letter), plain, apple),
                Some(Command::NorthUp)
            );
        }
        assert_eq!(command(Key::Char('n'), primary, apple), None);
        for modifiers in [plain, shift, primary] {
            assert_eq!(
                command(Key::Char('+'), modifiers, apple),
                Some(Command::ZoomIn)
            );
            assert_eq!(
                command(Key::Char('='), modifiers, apple),
                Some(Command::ZoomIn)
            );
            assert_eq!(
                command(Key::Char('-'), modifiers, apple),
                Some(Command::ZoomOut)
            );
        }
        assert_eq!(command(Key::Char('+'), alt, apple), None);
        assert_eq!(command(Key::Char('x'), plain, apple), None);
    }
    assert_eq!(command(Key::Up, north, true), Some(Command::NorthUp));
    assert_eq!(command(Key::Up, north, false), None);
}

/// Criterion 4.
#[test]
fn a_command_moves_the_map_about_its_middle() {
    let mut controller = zoomed();
    controller.credit_shown = true;
    let (at, size) = (place(&controller), controller.view.camera.size());
    controller.run(Command::Clockwise);
    assert!(!controller.credit_shown);
    assert!((controller.bearing() - 345.0).abs() < 1e-9);
    controller.run(Command::Anticlockwise);
    controller.run(Command::Anticlockwise);
    assert!((controller.bearing() - 15.0).abs() < 1e-9);
    controller.run(Command::NorthUp);
    assert_eq!(controller.bearing(), 0.0);
    controller.run(Command::ZoomIn);
    assert!(controller.view.camera.size() > size);
    controller.run(Command::ZoomOut);
    assert!((controller.view.camera.size() - size).abs() < 1e-6);
    let now = place(&controller);
    assert!((now.0 - at.0).abs() < 1e-6 && (now.1 - at.1).abs() < 1e-6);
}
