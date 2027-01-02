//! SPEC-0372: lines that say their own time.

use super::*;

/// 2026-12-01, when these tests say the app was built.
const BUILT: i64 = 1_796_083_200_000;
/// 2026-12-20T12:00:00Z, what the computer's clock showed at the start.
const NOON: i64 = 1_797_768_000_000;
const SECONDS: i64 = NOON / 1000;

fn rmc(second: u32) -> Vec<u8> {
    sentence(&format!(
        "GPRMC,1200{second:02}.00,A,4807.038,N,01131.000,E,5.0,90.0,201226,,,A"
    ))
}

/// A receiver at 0 and, at 1, a feed that is `configured` seconds late and whose lines may say
/// their time. Nothing has said the date yet.
fn pipeline_of(log: bool, configured: u64, from_tags: bool) -> Pipeline {
    let source = |name: &str| Source {
        name: name.to_owned(),
        ..Source::default()
    };
    let feed = Source {
        late: Duration::from_secs(configured),
        late_from_tags: from_tags,
        log,
        ..source("feed")
    };
    let mut p = Pipeline::build([source("gps"), feed].into_iter());
    p.set_built(BUILT);
    p.set_computer_clock(NOON, ms(0));
    p
}

/// The same, once the receiver has said that the computer's clock is right.
fn checked(configured: u64) -> Pipeline {
    let mut p = pipeline_of(false, configured, true);
    line(&mut p, 0, 1000, rmc(1));
    line(&mut p, 0, 2000, rmc(2));
    p
}

/// A position of the ship behind a tag block that says `time`, read at `millis`.
fn tagged(p: &mut Pipeline, millis: u64, time: i64) {
    let block = format!("c:{time}");
    let sum = block.bytes().fold(0, |sum, byte| sum ^ byte);
    let body = format!(
        "AIVDM,1,1,,A,{},0",
        position_report(SHIP, 53.5 + millis as f64 * 1e-9, 9.9)
    );
    let mut bytes = format!("\\{block}*{sum:02X}\\").into_bytes();
    bytes.extend(ais(&body).into_bytes());
    // The store takes nothing from far ahead of where it was last told the time is.
    p.tick(ms(millis - 100));
    line(p, 1, millis, bytes);
    p.tick(ms(millis));
}

/// When the position of the ship was received, by what was stamped.
fn received(p: &Pipeline, millis: u64) -> Option<Duration> {
    let snapshot = p.cell().load();
    let motion = snapshot.target(211_000_001)?.motion(ms(millis))?;
    Some(Duration::from_nanos(motion.group.received.as_nanos()))
}

// Criterion 2.
#[test]
fn a_line_is_as_late_as_its_time_says() {
    let mut p = checked(300);
    tagged(&mut p, 100_000, SECONDS + 70);
    assert_eq!(received(&p, 100_000), Some(Duration::from_secs(70)));
    // In milliseconds too.
    tagged(&mut p, 200_000, (SECONDS + 190) * 1000 + 500);
    assert_eq!(received(&p, 200_000), Some(Duration::from_millis(190_500)));
}

// Criterion 3.
#[test]
fn a_line_within_the_accuracy_of_the_date_is_not_late() {
    let mut p = checked(300);
    tagged(&mut p, 100_000, SECONDS + 98);
    assert_eq!(received(&p, 100_000), Some(Duration::from_secs(100)));
    tagged(&mut p, 200_000, SECONDS + 202);
    assert_eq!(received(&p, 200_000), Some(Duration::from_secs(200)));
}

// Criteria 4 and 5.
#[test]
fn a_time_that_cannot_be_used_leaves_the_configured_figure() {
    // Ahead of the date by more than it is accurate to.
    let mut p = checked(30);
    tagged(&mut p, 100_000, SECONDS + 103);
    assert_eq!(received(&p, 100_000), Some(Duration::from_secs(70)));
    // No satellite time was accepted: the computer's clock is not trusted.
    let mut p = pipeline_of(false, 30, true);
    tagged(&mut p, 100_000, SECONDS + 10);
    assert_eq!(received(&p, 100_000), Some(Duration::from_secs(70)));
    // A line from before the engine started is not taken.
    let mut p = checked(0);
    tagged(&mut p, 100_000, SECONDS - 10);
    assert_eq!(received(&p, 100_000), None);
}

// Criteria 1 and 7: a connection that does not ask, and a log, go by the figure.
#[test]
fn a_time_is_only_believed_where_the_connection_says_so() {
    for (log, from_tags) in [(false, false), (true, true)] {
        let mut p = pipeline_of(log, 30, from_tags);
        line(&mut p, 0, 1000, rmc(1));
        line(&mut p, 0, 2000, rmc(2));
        tagged(&mut p, 100_000, SECONDS + 10);
        assert_eq!(received(&p, 100_000), Some(Duration::from_secs(70)));
    }
}

// Criterion 6.
#[test]
fn such_a_connection_comes_after_a_live_one() {
    let live = documents::tier(100, Duration::ZERO, false);
    let tagged = documents::tier(1, Duration::ZERO, true);
    assert!(live < tagged);
}
