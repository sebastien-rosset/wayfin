//! SPEC-0148 criterion 13: the model is a library of its own, shared between threads.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use geodesy::magnetic::{Date, Model};
use geodesy::{Distance, Position};

#[test]
fn one_model_gives_every_thread_the_same_answers() {
    let mut text = String::from("2025.0 TEST 01/01/2025\n");
    for n in 1..=12 {
        for m in 0..=n {
            let g = if (n, m) == (1, 0) { -29_000.0 } else { 0.0 };
            text.push_str(&format!("{n} {m} {g} 0 0 0\n"));
        }
    }
    text.push_str("999999\n");
    let model = Model::read(text.as_bytes()).unwrap();
    let ask = || {
        model.variation(
            Position::from_degrees(12.0, 34.0).unwrap(),
            Distance::ZERO,
            Date::from_year(2026.0).unwrap(),
        )
    };
    let here = ask();
    assert!(here.is_ok());
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(ask)).collect();
        for thread in threads {
            assert_eq!(thread.join().unwrap(), here);
        }
    });
}
