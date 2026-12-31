//! Whether the engine listens for the crew's watches (SPEC-0232).

#![allow(clippy::expect_used)]

use engine_api::{Engine, Event};

fn directory(name: &str, settings: Option<&str>) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("engine-watch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a directory");
    if let Some(settings) = settings {
        std::fs::write(path.join("watch.toml"), settings).expect("written");
    }
    path
}

fn problems(engine: &engine::Handle) -> Vec<String> {
    engine
        .notices(0)
        .into_iter()
        .filter_map(|notice| match notice.event {
            Event::Problem(why) => Some(why),
            _ => None,
        })
        .collect()
}

// SPEC-0232, criterion 11.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[test]
fn a_system_without_support_is_told_why_and_everything_else_runs() {
    let data = directory("unsupported", Some("schema = 1\nreceive = true\n"));
    let engine = engine::start(&data).expect("an engine");
    let said = problems(&engine);
    assert!(
        said.iter()
            .any(|why| why.contains("watch") && why.contains("not supported")),
        "{said:?}"
    );
    assert!(!engine.has_failed());
}

// SPEC-0232, criterion 11: a Linux computer with no Bluetooth, as a build server is. One that has
// an adapter would offer the service instead, so there is nothing to check on it.
#[cfg(target_os = "linux")]
#[test]
fn a_computer_without_bluetooth_is_told_why_and_everything_else_runs() {
    let adapters = std::fs::read_dir("/sys/class/bluetooth").map_or(0, Iterator::count);
    if adapters > 0 {
        return;
    }
    let data = directory("no-bluetooth", Some("schema = 1\nreceive = true\n"));
    let engine = engine::start(&data).expect("an engine");
    let started = std::time::Instant::now();
    let told = |why: &String| why.contains("watch") && why.contains("Bluetooth cannot be used");
    while !problems(&engine).iter().any(told) {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "{:?}",
            problems(&engine)
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(!engine.has_failed());
}

// SPEC-0232, criterion 11: the watches are asked for, or they are not.
#[test]
fn the_watches_are_not_listened_for_unless_asked() {
    let data = directory("unasked", None);
    let engine = engine::start(&data).expect("an engine");
    let said = problems(&engine);
    assert!(!said.iter().any(|why| why.contains("watch")), "{said:?}");
}

// SPEC-0234, criterion 7: `send` without `receive` asks for the radio too.
#[cfg(not(target_os = "macos"))]
#[test]
fn sending_alone_asks_for_the_radio() {
    let data = directory("sending", Some("schema = 1\nsend = true\n"));
    let engine = engine::start(&data).expect("an engine");
    // The radio is opened on its own thread, so what is wrong is said later.
    let started = std::time::Instant::now();
    while !problems(&engine).iter().any(|why| why.contains("watch")) {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "{:?}",
            problems(&engine)
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
