//! Tests for SPEC-0076, criteria 4 and 5.

use std::path::{Path, PathBuf};

use config::Layer;

use super::*;

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|&s| s.to_owned()).collect()
}

// Criterion 4.
#[test]
fn the_committed_schema_is_what_the_registry_generates() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/settings.schema.json");
    let committed = std::fs::read_to_string(path).expect("docs/settings.schema.json");
    let generated = registry().expect("registry").schema();
    assert_eq!(
        committed, generated,
        "write the generated schema to the file"
    );
    assert!(generated.contains("\"vessel.mmsi\""));
}

#[test]
fn the_own_mmsi_takes_only_the_number_of_a_vessel() {
    let registry = registry().expect("registry");
    let with = |text: &str| registry.resolve([], [("vessel.mmsi".to_owned(), text.to_owned())]);
    for good in ["211000001", "982110001", "002110001", "123456789"] {
        assert!(with(good).is_ok(), "{good}");
    }
    for bad in [
        "",
        "21100000",
        "2110000010",
        "21100000a",
        "+21100001",
        "000000000",
        "970000001",
        "972000001",
        "974000001",
    ] {
        assert!(with(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_settings_arguments_are_taken_out() {
    let found = split(&strings(&[
        "a=udp:0.0.0.0:1",
        "--set",
        "vessel.mmsi=211000001",
        "--data-dir",
        "/d",
    ]))
    .expect("arguments");
    assert_eq!(found.data_dir.as_deref(), Some(Path::new("/d")));
    assert_eq!(
        found.overrides,
        [("vessel.mmsi".to_owned(), "211000001".to_owned())]
    );
    assert_eq!(found.rest, strings(&["a=udp:0.0.0.0:1"]));
    for bad in [
        &["--set"][..],
        &["--set", "vessel.mmsi"],
        &["--data-dir"],
        &["--data-dir", "/a", "--data-dir", "/b"],
    ] {
        assert!(split(&strings(bad)).is_err(), "{bad:?}");
    }
}

// Criterion 5.
#[test]
fn the_files_of_the_data_directory_are_read() {
    let directory = std::env::temp_dir().join(format!("settings-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("directory");
    let registry = registry().expect("registry");
    let arguments = Arguments {
        data_dir: Some(directory.clone()),
        ..Arguments::default()
    };
    // No file: nothing, and nothing wrong.
    let none = load(&registry, &arguments).expect("settings");
    assert_eq!((none.text("vessel.mmsi"), none.problems.len()), (None, 0));

    let file = directory.join("vessel.toml");
    let read = |text: &str| {
        std::fs::write(&file, text).expect("file");
        load(&registry, &arguments).expect("settings")
    };
    let good = read("schema = 1\nmmsi = \"211000001\"\n");
    assert_eq!(good.get("vessel.mmsi").map(|(_, l)| l), Some(Layer::Saved));
    assert!(good.problems.is_empty(), "{:?}", good.problems);
    // A file of a later version, with a key this one does not know.
    let later = read("schema = 2\nmmsi = \"211000001\"\nhull = \"blue\"\n");
    assert_eq!(later.text("vessel.mmsi"), Some("211000001"));
    assert_eq!(later.problems.len(), 2);
    assert!(later.problems.iter().any(|p| p.contains("vessel.schema")));
    assert!(later.problems.iter().any(|p| p.contains("vessel.hull")));
    for bad in [
        "schema = 1\nmmsi = 211000001\n",
        "mmsi = \n",
        "schema = 1\nmmsi = [1]\n",
    ] {
        let found = read(bad);
        assert_eq!(found.text("vessel.mmsi"), None, "{bad}");
        assert_eq!(found.problems.len(), 1, "{bad}: {:?}", found.problems);
    }
    // Nothing was written back.
    assert_eq!(
        std::fs::read_to_string(&file).expect("file"),
        "schema = 1\nmmsi = [1]\n"
    );
    // A directory where the file should be cannot be read.
    std::fs::remove_file(&file).expect("remove");
    std::fs::create_dir(&file).expect("directory");
    assert_eq!(
        load(&registry, &arguments)
            .expect("settings")
            .problems
            .len(),
        1
    );
    let _ = std::fs::remove_dir_all(directory);
}

// Criterion 5.
#[test]
fn a_data_directory_that_is_not_there_is_an_error() {
    let registry = registry().expect("registry");
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    for path in [PathBuf::from("/no/such/directory"), PathBuf::new(), file] {
        let arguments = Arguments {
            data_dir: Some(path.clone()),
            ..Arguments::default()
        };
        assert!(load(&registry, &arguments).is_err(), "{path:?}");
    }
}

// SPEC-0077, criterion 3.
#[test]
fn the_committed_connection_schema_is_what_the_fields_generate() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/connection.schema.json");
    let committed = std::fs::read_to_string(path).expect("docs/connection.schema.json");
    assert_eq!(
        committed,
        connection_schema(),
        "write the generated schema to the file"
    );
    assert!(committed.contains("\"transducer\""));
}
