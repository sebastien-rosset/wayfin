//! Times as a person reads them. `offset` is the seconds the zone is ahead of UTC.

/// The hour and minute, as `14:32`.
#[must_use]
pub fn clock(_millis: i64, _offset: i32) -> String {
    String::new()
}

/// The day, as `Fri 1 Jan`.
#[must_use]
pub fn date(_millis: i64, _offset: i32) -> String {
    String::new()
}

/// How far `view` is from `now`, as `+1 d 0 h`, `+2 h 05 min` or `-45 min`.
#[must_use]
pub fn distance(_view: i64, _now: i64) -> String {
    String::new()
}
