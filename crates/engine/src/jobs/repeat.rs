//! The local time a daily job keeps (SPEC-0344).

use std::path::Path;

use engine_api::{LocalRepeat, LocalTimes, NewJob, Position, When, WhenError, Zone};
use serde_json::{Value, json};

use crate::local_time::Standalone;

const DAY: i64 = 24 * 3_600_000;

/// A run this shortly before the time counts for it.
const COUNTS_FOR: i64 = 6 * 3_600_000;

/// What a new job keeps: its time of day and zone, when it starts at a local time and repeats
/// every whole days.
pub(super) fn kept(new: &NewJob<When>) -> Option<LocalRepeat> {
    let When::Local { clock, zone } = new.not_before.as_ref()? else {
        return None;
    };
    new.every.filter(|every| every % DAY == 0 && *every > 0)?;
    // The offset of the first date says nothing of the later ones.
    let zone = match zone {
        Zone::NamedOffset { name, .. } => Zone::Named(name.clone()),
        other => other.clone(),
    };
    Some(LocalRepeat {
        time_of_day: clock.rem_euclid(DAY),
        zone,
    })
}

/// The first instant at which the zone shows the time, `every` less a day or more after a run at
/// `ran`; `None` when the zone cannot be read. `here` is where the boat is, for `display`.
pub(super) fn next(
    data: &Path,
    here: Option<Position>,
    kept: &LocalRepeat,
    every: i64,
    ran: i64,
) -> Option<i64> {
    let times = Standalone::open(data).ok()?.at_position(here);
    let after = ran.saturating_add(every - DAY);
    let local = times.time_in(&kept.zone, &When::Utc(after)).ok()?;
    let first = local.local_millis.div_euclid(DAY);
    // A day whose time the run has passed is skipped, so four days are plenty.
    (first..first.saturating_add(4)).find_map(|day| {
        let clock = day.saturating_mul(DAY).saturating_add(kept.time_of_day);
        let shown = When::Local {
            clock,
            zone: kept.zone.clone(),
        };
        let at = match times.instant(&shown) {
            Ok(at) => at,
            // The instant the clock moves to.
            Err(WhenError::Skipped { after, .. }) => after.at,
            Err(WhenError::Repeated { earlier, .. }) => earlier.at,
            Err(_) => return None,
        };
        (at > after.saturating_add(COUNTS_FOR)).then_some(at)
    })
}

pub(super) fn written(kept: &LocalRepeat) -> String {
    let zone = match &kept.zone {
        Zone::Named(name) | Zone::NamedOffset { name, .. } => json!({ "named": name }),
        Zone::Offset(offset) => json!({ "offset": offset }),
        Zone::At(position) => json!({
            "at": [position.latitude_degrees(), position.longitude_degrees()]
        }),
        Zone::Display => json!({ "display": true }),
    };
    json!({ "time": kept.time_of_day, "zone": zone }).to_string()
}

pub(super) fn read(text: &str) -> Option<LocalRepeat> {
    let value: Value = serde_json::from_str(text).ok()?;
    let zone = value.get("zone")?;
    let zone = if let Some(name) = zone.get("named") {
        Zone::Named(name.as_str()?.to_owned())
    } else if let Some(offset) = zone.get("offset") {
        Zone::Offset(i32::try_from(offset.as_i64()?).ok()?)
    } else if let Some(at) = zone.get("at") {
        let degrees = |n: usize| at.get(n)?.as_f64();
        Zone::At(Position::from_degrees(degrees(0)?, degrees(1)?).ok()?)
    } else {
        zone.get("display")?;
        Zone::Display
    };
    Some(LocalRepeat {
        time_of_day: value.get("time")?.as_i64()?,
        zone,
    })
}
