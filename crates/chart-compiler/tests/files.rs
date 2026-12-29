//! SPEC-0200: the text files that the features of NOAA cells name are kept with them.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use chart_compiler::compile::compile;
use database::chart::Charts;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// Criteria 1, 3, 4, 5 and 7.
#[test]
fn the_files_a_cell_names_are_kept_with_it() {
    let dir = Dir(std::env::temp_dir().join(format!("files-{}", std::process::id())));
    let noaa = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/noaa/enc-wa");
    let (set, data) = (dir.0.join("set"), dir.0.join("data"));
    copy(&noaa.join("US5SEAMJ"), &set);
    std::fs::create_dir_all(&data).unwrap();
    compile(&set, &data).unwrap();

    let folder = set.join("ENC_ROOT/US5SEAMJ");
    let mut charts = Charts::open(&data).unwrap();
    let names = charts.referred("US5SEAMJ").unwrap();
    let carried: Vec<&String> = names.iter().filter(|n| folder.join(n).is_file()).collect();
    assert!(!carried.is_empty(), "{names:?}");
    for name in &carried {
        let disk = std::fs::read(folder.join(name)).unwrap();
        let kept = charts.file("US5SEAMJ", &name.to_lowercase()).unwrap();
        assert_eq!(kept, Some(disk), "{name}");
    }
    assert_eq!(charts.file("US5SEAMJ", "README.TXT").unwrap(), None);
    assert_eq!(charts.file("NONE", carried[0]).unwrap(), None);
    drop(charts);

    // A file that is not what the catalogue says, or is gone, leaves the one kept before.
    let first = carried[0].clone();
    let before = std::fs::read(folder.join(&first)).unwrap();
    std::fs::write(folder.join(&first), b"changed").unwrap();
    compile(&set, &data).unwrap();
    let kept = |data: &Path| {
        Charts::open(data)
            .unwrap()
            .file("US5SEAMJ", &first)
            .unwrap()
    };
    assert_eq!(kept(&data), Some(before.clone()));
    std::fs::remove_file(folder.join(&first)).unwrap();
    compile(&set, &data).unwrap();
    assert_eq!(kept(&data), Some(before));

    charts = Charts::open(&data).unwrap();
    assert!(charts.remove("US5SEAMJ").unwrap());
    assert_eq!(charts.file("US5SEAMJ", &first).unwrap(), None);
}
