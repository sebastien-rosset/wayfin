#![allow(clippy::expect_used, clippy::panic)]

use std::path::Path;

use engine_api::{Position, Quality, SourceId, TrackPoint, Tracked};

use super::*;

const UTC: i64 = 1_800_000_000_000;
const DAY: Duration = Duration::from_secs(86_400);
/// Shortly after a start: what is restored lies before it.
const NOW: Monotonic = Monotonic::from_secs(5);

fn directory(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("saved-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    directory
}

fn date(source: DateSource, millis: i64) -> EngineDate {
    EngineDate {
        millis: Some(millis),
        source,
        computer_ahead: None,
    }
}

fn point(at: Monotonic) -> Point {
    Point {
        point: TrackPoint {
            at,
            position: Position::from_degrees(50.0, -4.0).expect("a position"),
            speed: None,
            course: None,
            turn: None,
            source: SourceId::new("ais"),
            quality: Quality::Good,
            basis: engine_api::Basis::Measured,
            fix: None,
        },
        until: at.plus(Duration::from_secs(10)),
    }
}

fn history() -> History {
    let mut history = History::default();
    history.set_lengths(Duration::from_secs(3600), DAY);
    history.save_older();
    history
}

fn saver(data: &Path) -> Saver {
    let mut saver =
        Saver::start(data.to_owned(), DAY, |problem| panic!("{problem}")).expect("a thread");
    saver.every = Duration::ZERO;
    saver
}

/// What a saver that has read the file puts back at `utc`.
fn restored(data: &Path, source: DateSource, utc: i64) -> Vec<TrackPoint> {
    let mut saver = saver(data);
    let mut history = history();
    let started = Instant::now();
    while saver.waiting.is_none() && !saver.restored {
        saver.look(&mut history, NOW, &date(DateSource::Unknown, utc));
        assert!(started.elapsed() < Duration::from_secs(10), "not read");
        std::thread::sleep(Duration::from_millis(5));
    }
    saver.look(&mut history, NOW, &date(source, utc));
    history.track(
        Tracked::Target(7),
        Monotonic::MIN,
        Monotonic::from_secs(u64::from(u32::MAX)),
    )
}

#[test]
fn what_one_run_saved_the_next_has_at_the_same_time() {
    let data = directory("again");
    let ago = |seconds| NOW.minus(Duration::from_secs(seconds));
    {
        let mut saver = saver(&data);
        // As if it had been recorded now.
        saver.save(
            vec![Kept::Point {
                of: Tracked::Target(7),
                point: point(ago(600)),
            }],
            NOW,
            UTC,
        );
    }
    let points = restored(&data, DateSource::Satellites, UTC + 60_000);
    let times: Vec<Monotonic> = points.iter().map(|point| point.at).collect();
    assert_eq!(times, [ago(660)]);
    // SPEC-0166, criterion 6: the computer's clock alone places nothing.
    assert_eq!(restored(&data, DateSource::ComputerUnchecked, UTC), []);
    // Older than what is kept, or later than now, is dropped.
    assert_eq!(
        restored(&data, DateSource::Satellites, UTC + 2 * 86_400_000),
        []
    );
    assert_eq!(
        restored(&data, DateSource::Satellites, UTC - 86_400_000),
        []
    );
}

#[test]
fn nothing_is_saved_without_a_checked_date() {
    let data = directory("unchecked");
    let mut history = history();
    history.restore(Vec::new());
    let mut saver = saver(&data);
    saver.finish(&mut history, NOW, &date(DateSource::ComputerUnchecked, UTC));
    drop(saver);
    assert_eq!(Stored::open(&data).expect("opens").load(), Ok(Vec::new()));
}
