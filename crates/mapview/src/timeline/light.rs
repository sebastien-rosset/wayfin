//! The light on the ruler (SPEC-0314): where it is night, dawn, day and dusk.

use engine_api::{Daylight, SunEventKind, SunEvents};

use super::DAY;

/// The longest span that is shaded.
pub const LONGEST: i64 = 10 * DAY;

/// How light a part of the ruler is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    /// The sun is more than 6° below the horizon.
    Night,
    /// From civil dawn to sunrise.
    Dawn,
    /// The sun is up.
    Day,
    /// From sunset to civil dusk.
    Dusk,
    /// A civil twilight that the ruler does not say to be dawn or dusk.
    Twilight,
}

/// A part of the ruler in one light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shade {
    /// Its light.
    pub light: Light,
    /// Where it begins, in the ruler's pixels.
    pub from: f64,
    /// Where it ends.
    pub to: f64,
    /// What is written in it; empty where there is no room.
    pub name: &'static str,
}

/// The narrowest band that is named, in logical pixels.
const NAMED: f64 = 50.0;

/// The light that a change begins; none for one that changes nothing that is shaded.
fn begins(kind: SunEventKind) -> Option<Light> {
    match kind {
        SunEventKind::CivilDawn => Some(Light::Dawn),
        SunEventKind::Sunrise => Some(Light::Day),
        SunEventKind::Sunset => Some(Light::Dusk),
        SunEventKind::CivilDusk => Some(Light::Night),
        SunEventKind::AstronomicalDawn
        | SunEventKind::NauticalDawn
        | SunEventKind::NauticalDusk
        | SunEventKind::AstronomicalDusk => None,
    }
}

/// The light at the time of `events`' start.
fn start(events: &SunEvents) -> Light {
    match events.at_start {
        Daylight::Day => Light::Day,
        Daylight::CivilTwilight => {
            // Named by how it ends: at sunrise it was dawn, at civil dusk it was dusk.
            let end = events.events.iter().find_map(|event| begins(event.kind));
            match end {
                Some(Light::Day) => Light::Dawn,
                Some(Light::Night) => Light::Dusk,
                _ => Light::Twilight,
            }
        }
        Daylight::NauticalTwilight | Daylight::AstronomicalTwilight | Daylight::Night => {
            Light::Night
        }
    }
}

fn name(light: Light) -> &'static str {
    match light {
        Light::Night => "Night",
        Light::Dawn => "Dawn",
        Light::Day => "Day",
        Light::Dusk => "Dusk",
        Light::Twilight => "Twilight",
    }
}

/// The shades of a ruler from `first` to `last`, `width` pixels wide. `events` are the light at
/// some time not after `first` and its changes from then to `last` at least.
#[must_use]
pub fn shades(events: &SunEvents, first: i64, last: i64, width: f64) -> Vec<Shade> {
    let span = last.saturating_sub(first);
    if !(width.is_finite() && width > 0.0) || span <= 0 || span > LONGEST {
        return Vec::new();
    }
    #[allow(clippy::cast_precision_loss)]
    let x = |time: i64| time.saturating_sub(first) as f64 / span as f64 * width;
    let mut light = start(events);
    let mut since = first;
    let mut bands = Vec::new();
    let changes: Vec<(i64, Light)> = events
        .events
        .iter()
        .filter_map(|event| Some((event.time, begins(event.kind)?)))
        .collect();
    for (index, &(time, begun)) in changes.iter().enumerate() {
        // A dawn ends at sunrise and a dusk at civil dusk; a twilight that ends otherwise is
        // neither.
        let after = changes.get(index + 1).map(|change| change.1);
        let next = match (begun, after) {
            (Light::Dawn, Some(after)) if after != Light::Day => Light::Twilight,
            (Light::Dusk, Some(after)) if after != Light::Night => Light::Twilight,
            _ => begun,
        };
        if time >= last {
            break;
        }
        if time > since {
            bands.push((light, since, time));
            since = time;
        }
        light = next;
    }
    bands.push((light, since, last));
    bands
        .into_iter()
        .map(|(light, from, to)| {
            let (from, to) = (x(from), x(to));
            Shade {
                light,
                from,
                to,
                name: if to - from >= NAMED { name(light) } else { "" },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
