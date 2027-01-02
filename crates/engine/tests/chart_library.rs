//! SPEC-0198, criteria 1 to 5: adding, removing and listing charts through `engine-api`.

#![allow(clippy::unwrap_used)]

#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use chart::model::{Behind, Cell, Header, Staleness, Value};
use database::chart::{Charts, Sources};
#[cfg(unix)]
use engine_api::RasterError;
use engine_api::{
    Area, ChartChange, ChartImportError, ChartQueryError, ChartRead, ChartSigning, RasterChart,
    Stop,
};
#[cfg(unix)]
use engine_api::{
    CertificateError, ChartCertificate, ChartPermit, PermitError, PermitImported, PermitState,
};

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("library-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn add(&self, name: &str, behind: Option<Behind>) {
        let header = Header {
            name: name.into(),
            agency: 550,
            edition: 3,
            update: 1,
            issued: (2026, 12, 1),
            behind,
            usage: Value::Given(5),
            scale: Value::Given(20_000),
            vertical_datum: Value::Absent,
            sounding_datum: Value::Absent,
            signing: ChartSigning::Verified,
        };
        let cell = Cell::new(header, vec![], vec![], vec![], vec![]).unwrap();
        Charts::open(&self.0)
            .unwrap()
            .add(&cell, &Sources::new())
            .unwrap();
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn installed_cells_are_listed_and_removed() {
    let dir = Dir::new();
    assert_eq!(engine::charts(&dir.0).unwrap().installed(), Ok(vec![]));
    let behind = Behind {
        next: 2,
        why: Staleness::Missing,
    };
    dir.add("B", Some(behind));
    dir.add("A", None);
    let cells = engine::charts(&dir.0).unwrap().installed().unwrap();
    let listed: Vec<_> = cells
        .iter()
        .map(|c| (c.name.as_str(), c.edition, c.update, c.behind))
        .collect();
    assert_eq!(listed, [("A", 3, 1, None), ("B", 3, 1, Some(behind))]);
    let mut library = engine::chart_library(&dir.0, None);
    assert_eq!(library.remove("A"), Ok(true));
    assert_eq!(library.remove("A"), Ok(false));
    let cells = engine::charts(&dir.0).unwrap().installed().unwrap();
    assert_eq!(cells.len(), 1);
}

/// Raster charts are read and removed (SPEC-0237, criteria 8 and 10).
#[test]
fn raster_charts_are_listed_read_and_removed() {
    let dir = Dir::new();
    let chart = RasterChart {
        number: "7".into(),
        name: "Sound".into(),
        scale: None,
        bounds: Area {
            south: 47.0,
            north: 48.0,
            west: -123.0,
            east: -122.0,
        },
        min_zoom: 9,
        max_zoom: 9,
    };
    let tiles = database::chart::Tiles::from([((9, 1, 2), vec![5])]);
    Charts::open(&dir.0)
        .unwrap()
        .put_raster(&chart, &tiles)
        .unwrap();
    let charts = engine::charts(&dir.0).unwrap();
    assert_eq!(charts.rasters(), Ok(vec![chart]));
    assert_eq!(charts.raster_tile("7", 9, 1, 2), Ok(Some(vec![5])));
    assert_eq!(charts.raster_tile("7", 9, 2, 2), Ok(None));
    let mut library = engine::chart_library(&dir.0, None);
    assert_eq!(library.remove_raster("7"), Ok(true));
    assert_eq!(library.remove_raster("7"), Ok(false));
}

#[test]
fn a_store_that_cannot_be_used_is_said() {
    let dir = Dir::new();
    std::fs::write(dir.0.join("charts.db"), b"not a store").unwrap();
    let mut library = engine::chart_library(&dir.0, None);
    assert!(matches!(
        library.remove("A"),
        Err(ChartQueryError::Unreadable(_))
    ));
}

#[test]
fn a_compiler_that_is_not_there_is_said() {
    let dir = Dir::new();
    let missing = dir.0.join("no-compiler");
    let mut library = engine::chart_library(&dir.0, Some(&missing));
    let stop = Stop::default();
    assert!(matches!(
        library.add_set(&dir.0, &mut |_| {}, &stop),
        Err(ChartImportError::NoCompiler(_))
    ));
    // SPEC-0198, criterion 9: a stop told before the call runs no compiler.
    stop.stop();
    assert_eq!(
        library.add_set(&dir.0, &mut |_| {}, &stop),
        Err(ChartImportError::Cancelled { done: vec![] })
    );
}

#[cfg(unix)]
mod with_a_stand_in {
    use super::*;
    use engine_api::{ChartImported, ChartOutcome};

    fn add(set: &str) -> Result<Vec<ChartImported>, ChartImportError> {
        let dir = Dir::new();
        let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stand-in-compiler.sh");
        engine::chart_library(&dir.0, Some(&compiler)).add_set(
            &dir.0.join(set),
            &mut |_| {},
            &Stop::default(),
        )
    }

    fn add_raster(file: &str, stop: &Stop) -> Result<RasterChart, RasterError> {
        let dir = Dir::new();
        let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stand-in-compiler.sh");
        engine::chart_library(&dir.0, Some(&compiler)).add_raster(&dir.0.join(file), stop)
    }

    /// SPEC-0237, criteria 8, 9 and 11: what the compiler says is answered.
    #[test]
    fn a_raster_chart_is_answered_or_refused() {
        let stop = Stop::default();
        let chart = add_raster("good", &stop).unwrap();
        assert_eq!((chart.number.as_str(), chart.max_zoom), ("7", 12));
        assert_eq!(
            add_raster("notes", &stop),
            Err(RasterError::Refused("not a chart".into()))
        );
        assert_eq!(
            add_raster("no-store", &stop),
            Err(RasterError::Store("damaged".into()))
        );
        for file in ["silent", "junk"] {
            let failed = add_raster(file, &stop);
            assert!(matches!(failed, Err(RasterError::Stopped(_))), "{failed:?}");
        }
    }

    #[test]
    fn a_raster_import_is_stopped() {
        let stop = std::sync::Arc::new(Stop::default());
        let told = std::sync::Arc::clone(&stop);
        let teller = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            told.stop();
        });
        let started = std::time::Instant::now();
        assert_eq!(add_raster("hangs", &stop), Err(RasterError::Cancelled));
        assert!(started.elapsed().as_secs() < 30);
        teller.join().unwrap();
        // Told before the call, the compiler is not run.
        assert_eq!(add_raster("good", &stop), Err(RasterError::Cancelled));
    }

    fn a() -> ChartImported {
        ChartImported {
            name: "A".into(),
            outcome: ChartOutcome::Added,
            behind: None,
            warnings: vec![],
        }
    }

    #[test]
    fn the_answer_has_each_cell() {
        let refused = ChartImported {
            name: "B".into(),
            outcome: ChartOutcome::Refused {
                marked: true,
                why: "Checksum".into(),
            },
            behind: None,
            warnings: vec!["no good".into()],
        };
        assert_eq!(add("good"), Ok(vec![a(), refused]));
    }

    #[test]
    fn a_compiler_that_dies_keeps_what_it_finished() {
        let Err(ChartImportError::Stopped { done, why }) = add("dies") else {
            panic!("not stopped");
        };
        assert_eq!(done, [a()]);
        assert!(!why.is_empty());
        for set in ["silent", "junk", "long"] {
            let stopped = add(set);
            assert!(
                matches!(&stopped, Err(ChartImportError::Stopped { done, .. }) if done.is_empty()),
                "{set}: {stopped:?}"
            );
        }
    }

    #[test]
    fn a_compiler_that_says_nonsense_and_stays_is_ended() {
        let began = std::time::Instant::now();
        let stopped = add("lingers");
        assert!(
            matches!(&stopped, Err(ChartImportError::Stopped { done, .. }) if done.is_empty()),
            "{stopped:?}"
        );
        assert!(began.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn permits_are_asked_of_the_compiler() {
        // SPEC-0218, criteria 1 and 2.
        let dir = Dir::new();
        let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stand-in-compiler.sh");
        let mut library = engine::chart_library(&dir.0, Some(&compiler));
        assert_eq!(library.user_permit(), Ok(Some("ABC".into())));
        let permit = ChartPermit {
            cell: "A".into(),
            server: "PM".into(),
            expires: (2026, 1, 2),
            state: PermitState::Expired,
        };
        assert_eq!(library.permits(), Ok(vec![permit]));
        let record = |cell: &str, refused: Option<&str>| PermitImported {
            cell: cell.into(),
            refused: refused.map(str::to_owned),
        };
        assert_eq!(
            library.add_permits(Path::new("good")),
            Ok(vec![record("A", None), record("B", Some("no good"))])
        );
        assert_eq!(
            library.add_permits(Path::new("notes")),
            Err(PermitError::NotAPermitFile("no list".into()))
        );
        assert_eq!(
            library.add_permits(Path::new("unknown")),
            Err(PermitError::Credentials("none".into()))
        );
        assert_eq!(
            library.add_permits(Path::new("no-store")),
            Err(PermitError::Store("damaged".into()))
        );
        // One that is cut short is not taken for a whole answer.
        assert!(matches!(
            library.add_permits(Path::new("cut")),
            Err(PermitError::Stopped(_))
        ));
    }

    #[test]
    fn each_cell_is_told_as_it_is_done_and_the_import_can_be_stopped() {
        // Criteria 8 and 9: the stand-in says one cell and then stays.
        let dir = Dir::new();
        let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stand-in-compiler.sh");
        let mut library = engine::chart_library(&dir.0, Some(&compiler));
        let began = std::time::Instant::now();
        let stop = Stop::default();
        let mut told = Vec::new();
        let stopped = library.add_set(
            &dir.0.join("slow"),
            &mut |cell| {
                told.push(cell.clone());
                stop.stop();
            },
            &stop,
        );
        assert_eq!(told, [a()]);
        assert_eq!(
            stopped,
            Err(ChartImportError::Cancelled { done: vec![a()] })
        );
        assert!(began.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn what_the_compiler_had_said_before_a_stop_is_done() {
        // Criterion 9: three cells are in the store when the client stops at the first.
        let dir = Dir::new();
        let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stand-in-compiler.sh");
        let mut library = engine::chart_library(&dir.0, Some(&compiler));
        let stop = Stop::default();
        let stopped = library.add_set(&dir.0.join("slow-three"), &mut |_| stop.stop(), &stop);
        assert_eq!(
            stopped,
            Err(ChartImportError::Cancelled {
                done: vec![a(), a(), a()]
            })
        );
    }

    #[test]
    fn a_compiler_that_hangs_can_be_stopped_from_another_thread() {
        // Criterion 9.
        let dir = Dir::new();
        let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stand-in-compiler.sh");
        let mut library = engine::chart_library(&dir.0, Some(&compiler));
        let began = std::time::Instant::now();
        let stop = Stop::default();
        let stopped = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(300));
                stop.stop();
            });
            library.add_set(&dir.0.join("hangs"), &mut |_| {}, &stop)
        });
        assert_eq!(stopped, Err(ChartImportError::Cancelled { done: vec![] }));
        assert!(began.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn what_fails_as_a_whole_is_said() {
        assert_eq!(
            add("not-a-set"),
            Err(ChartImportError::NotAnExchangeSet("no catalogue".into()))
        );
        assert_eq!(
            add("no-store"),
            Err(ChartImportError::Store("damaged".into()))
        );
    }
}

#[cfg(unix)]
#[test]
fn the_certificate_is_asked_of_the_compiler() {
    // SPEC-0213, criteria 9 and 10.
    let dir = Dir::new();
    let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stand-in-compiler.sh");
    let mut library = engine::chart_library(&dir.0, Some(&compiler));
    let iho = ChartCertificate {
        subject: "CN=IHO".into(),
        expires: (2040, 1, 2),
        expired: false,
    };
    assert_eq!(library.certificate(), Ok(Some(iho.clone())));
    assert_eq!(library.install_certificate(Path::new("good")), Ok(iho));
    assert_eq!(
        library.install_certificate(Path::new("notes")),
        Err(CertificateError::NotACertificate("not one".into()))
    );
    assert_eq!(
        library.install_certificate(Path::new("no-store")),
        Err(CertificateError::Store("damaged".into()))
    );
    // An answer that names no certificate is not an installation.
    assert!(matches!(
        library.install_certificate(Path::new("nothing")),
        Err(CertificateError::Stopped(_))
    ));
}
