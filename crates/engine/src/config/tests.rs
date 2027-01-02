//! Tests for SPEC-0076, criteria 4 and 5.

use std::path::{Path, PathBuf};

use config::{Layer, Value};

use navcore::alerts::Times;
use navcore::collision::Limits;

use super::*;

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
    let with = |text: &str| {
        let value = Value::Text(text.to_owned());
        registry.resolve([("vessel.mmsi".to_owned(), value)])
    };
    for good in ["211000001", "982110001", "002110001", "123456789"] {
        assert_eq!(with(good).text("vessel.mmsi"), Some(good), "{good}");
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
        assert_eq!(with(bad).text("vessel.mmsi"), None, "{bad}");
    }
}

// Criterion 5.
#[test]
fn the_files_of_the_data_directory_are_read() {
    let directory = std::env::temp_dir().join(format!("settings-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("directory");
    let registry = registry().expect("registry");
    // No file: nothing, and nothing wrong.
    let none = load(&registry, &directory).expect("settings");
    assert_eq!((none.text("vessel.mmsi"), none.problems.len()), (None, 0));

    let file = directory.join("vessel.toml");
    let read = |text: &str| {
        std::fs::write(&file, text).expect("file");
        load(&registry, &directory).expect("settings")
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
        load(&registry, &directory)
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
        assert!(load(&registry, &path).is_err(), "{path:?}");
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

#[test]
fn the_committed_recording_schema_is_what_the_fields_generate() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/recording.schema.json");
    let committed = std::fs::read_to_string(path).expect("docs/recording.schema.json");
    assert_eq!(recording_schema(), committed);
}

// SPEC-0101, criterion 1.
#[test]
fn the_committed_action_schema_is_what_the_fields_generate() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/action.schema.json");
    let committed = std::fs::read_to_string(path).expect("docs/action.schema.json");
    assert_eq!(action_schema(), committed);
}

#[test]
fn the_committed_anchor_schema_is_what_the_fields_generate() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/anchor.schema.json");
    let committed = std::fs::read_to_string(path).expect("docs/anchor.schema.json");
    assert_eq!(
        committed,
        anchor_schema(),
        "write the generated schema to the file"
    );
}

#[test]
fn the_committed_limit_schema_is_what_the_fields_generate() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/limit.schema.json");
    let committed = std::fs::read_to_string(path).expect("docs/limit.schema.json");
    assert_eq!(limit_schema(), committed);
}

// SPEC-0194, criterion 6.
#[test]
fn the_committed_routing_profile_schema_is_what_the_fields_generate() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/routing-profile.schema.json");
    let committed = std::fs::read_to_string(path).expect("docs/routing-profile.schema.json");
    assert_eq!(routing_profile_schema(), committed);
}

// SPEC-0108, criterion 8.
#[test]
fn a_limit_of_an_alarm_under_its_floor_leaves_the_one_in_force() {
    let registry = registry().expect("registry");
    let data = std::env::temp_dir().join(format!("alarm-limits-{}", std::process::id()));
    std::fs::create_dir_all(&data).expect("a directory");
    let write = |text: &str| std::fs::write(data.join("alarm.toml"), text).expect("written");
    let read = |held| alarm_limits(&registry, &data, held);

    let (none, problems) = read(Limits::default());
    assert_eq!((none, problems.len()), (Limits::default(), 0));
    write("schema = 1\ncpa = 500\nguard_radius = 100.0\n");
    let (held, problems) = read(Limits::default());
    assert_eq!(
        (held.cpa, held.guard_radius, problems.len()),
        (500.0, Some(100.0), 0)
    );
    write("schema = 1\ncpa = 10\nguard_radius = 10\ntcpa = 600\n");
    let (next, problems) = read(held);
    assert_eq!(
        (next.cpa, next.guard_radius, next.tcpa),
        (500.0, Some(100.0), 600.0)
    );
    assert_eq!(problems.len(), 2, "{problems:?}");
    write("not toml [");
    assert_eq!(read(next).0, next);
    write("");
    assert_eq!(read(next).0, next);
    write("schema = 1\ncpa = [500]\nguard_radius = [500]\ntcpa = 600\n");
    assert_eq!(read(next).0, next);
    // Taken out of the file, the defaults are back.
    write("schema = 1\n");
    assert_eq!(read(next).0, Limits::default());
    std::fs::remove_dir_all(&data).expect("removed");
}

// SPEC-0100, criteria 12 and 13.
#[test]
fn the_times_of_the_alerts_are_read_and_a_value_outside_leaves_the_one_in_force() {
    let registry = registry().expect("registry");
    let data = std::env::temp_dir().join(format!("alarm-times-{}", std::process::id()));
    std::fs::create_dir_all(&data).expect("a directory");
    let write = |text: &str| std::fs::write(data.join("alarm.toml"), text).expect("written");
    let read = |held| alert_times(&registry, &data, held);

    assert_eq!(read(Times::default()), Times::default());
    write("schema = 1\nsilence = 60\nescalation = 120\n");
    let set = read(Times::default());
    assert_eq!(
        (set.silence.as_secs(), set.escalate_after.as_secs()),
        (60, 120)
    );
    // Above the longest each may be.
    write("schema = 1\nsilence = 600\nescalation = 301\n");
    assert_eq!(read(set), set);
    let (_, problems) = alarm_limits(&registry, &data, Limits::default());
    assert_eq!(problems.len(), 2, "{problems:?}");
    write("schema = 1\n");
    assert_eq!(read(set), Times::default());
    std::fs::remove_dir_all(&data).expect("removed");
}

// SPEC-0250, criterion 7. `UPDATE_DOCS=1 cargo test -p engine committed` writes the files.
#[test]
fn the_committed_reference_is_what_the_declarations_generate() {
    use engine_api::ReferenceRead as _;
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference");
    let reference = crate::reference();
    for kind in reference.kinds() {
        let entries = reference.entries(kind).expect("a kind");
        let generated = config::reference::markdown(kind, &entries);
        let path = folder.join(format!("{kind}.md"));
        if std::env::var_os("UPDATE_DOCS").is_some() {
            std::fs::create_dir_all(&folder).expect("docs/reference");
            std::fs::write(&path, &generated).expect("write");
        }
        let committed = std::fs::read_to_string(&path).expect("docs/reference");
        assert_eq!(committed, generated, "{kind}: run with UPDATE_DOCS=1");
    }
}

// SPEC-0250, criterion 1: one entry for each declaration, and a safer side on the safety settings.
#[test]
fn every_declaration_has_one_entry() {
    use engine_api::{ReferenceRead as _, Safer};
    let reference = crate::reference();
    let entries = |kind| reference.entries(kind).expect("a kind");
    assert_eq!(entries("settings").len(), definitions().len());
    for (kind, of) in crate::reference::DOCUMENTS {
        let in_tables: usize = of.tables.iter().map(|table| table.fields.len()).sum();
        assert_eq!(entries(kind).len(), of.fields.len() + in_tables, "{kind}");
    }
    for entry in entries("settings") {
        let timed = ["alarm.silence", "alarm.escalation"].contains(&entry.name.as_str());
        if entry.name.starts_with("alarm.") {
            let side = if timed { Safer::Smaller } else { Safer::Larger };
            assert_eq!(entry.safer, side, "{}", entry.name);
        }
    }
    for entry in entries("routing-profile") {
        if entry.topic == "clearances" {
            assert_ne!(entry.safer, Safer::Neither, "{}", entry.name);
        }
    }
}

// SPEC-0250, criterion 3: the defaults that reading code fills in are the ones the entries give.
#[test]
fn a_document_that_states_nothing_has_what_the_entry_says() {
    let recording =
        crate::recording::documents::read("r", "schema = 1\nformat = \"candump\"").expect("read");
    assert!(recording.compress && recording.enabled);
    let rule =
        crate::actions::documents::read("a", "schema = 1\naction = \"sound\"").expect("read");
    let entries = {
        use engine_api::ReferenceRead as _;
        crate::reference().entries("action").expect("a kind")
    };
    let on = entries.iter().find(|entry| entry.name == "on").expect("on");
    for change in &rule.on {
        let name = crate::actions::documents::change_name(*change);
        assert!(on.absent.contains(name), "{name}");
    }
}

// SPEC-0317, criteria 10 and 11.
#[test]
fn the_saved_zone_follows_the_file_and_a_value_that_cannot_be_taken_keeps_the_one_in_force() {
    use crate::local_time::Display;
    use engine_api::ZoneChoice;

    let registry = registry().expect("registry");
    let data = std::env::temp_dir().join(format!("display-zone-{}", std::process::id()));
    std::fs::create_dir_all(&data).expect("a directory");
    let read = |text: &str| {
        std::fs::write(data.join("display.toml"), text).expect("written");
        let held = Display {
            choice: ZoneChoice::Utc,
            offset_minutes: 60,
            zone_name: Some("Europe/Paris".to_owned()),
        };
        let (display, problems) = display_zone(&registry, &data, held);
        (
            display.choice,
            display.offset_minutes,
            display.zone_name,
            problems.len(),
        )
    };
    let held = || Some("Europe/Paris".to_owned());

    // Taken out of the file, the defaults are back and there is no zone.
    assert_eq!(
        read("schema = 1\ntime_zone = \"fixed\"\n"),
        (ZoneChoice::Fixed, 0, None, 0)
    );
    assert_eq!(
        read("schema = 1\ntime_zone = \"named\"\nzone_name = \"Asia/Tokyo\"\n"),
        (ZoneChoice::Named, 0, Some("Asia/Tokyo".to_owned()), 0)
    );
    // Written and not taken, whether out of its pattern or of another kind.
    for bad in ["\"no such zone\"", "5", "[5]"] {
        let (_, _, name, problems) = read(&format!("schema = 1\nzone_name = {bad}\n"));
        assert_eq!((name, problems), (held(), 1), "{bad}");
    }
    assert_eq!(
        read("schema = 1\ntime_zone = \"mars\"\ntime_offset = 9999\n"),
        (ZoneChoice::Utc, 60, None, 2)
    );
    std::fs::remove_dir_all(&data).expect("removed");
}
