//! Tests for SPEC-0086, criterion 12: an engine that stopped by itself.

use navcore::store::Store;

use super::*;

/// A handle of an engine whose thread is gone, and which last saw a connection that was up.
fn stopped() -> Handle {
    let shared = Shared {
        said: Said::default(),
        connections: vec![Connection {
            name: "gps".to_owned(),
            state: Some(LinkState::Connected),
            ..Connection::default()
        }],
        finished: false,
    };
    let thread = std::thread::spawn(|| {});
    while !thread.is_finished() {
        std::thread::sleep(Duration::from_millis(1));
    }
    Handle {
        cell: Store::new(navcore::store::Config::new()).cell(),
        origin: Instant::now(),
        shared: Arc::new(Mutex::new(shared)),
        stop: Arc::default(),
        thread: Some(thread),
    }
}

#[test]
fn an_engine_that_stopped_is_failed_not_finished_and_shows_no_connection_as_up() {
    let engine = stopped();
    assert!(engine.has_failed());
    assert!(!engine.is_finished());
    assert!(engine.connections().is_empty());
}
