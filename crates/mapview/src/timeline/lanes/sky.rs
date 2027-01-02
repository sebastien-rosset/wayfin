//! The sky lane (SPEC-0356): what the sky is like, as icons or as a curve of cloud cover.

use engine_api::{
    Amount, Daylight, ForecastSample, Measure, PrecipitationType, SunEventKind, SunEvents,
};

use super::paths::{self, Pen, Sky};
use super::{Data, Drawing, LaneFace, Ruler, chosen, hatch_past, head, of, unread};

/// The least rain that is drawn, in millimetres an hour.
const RAIN: f64 = 0.1;
/// Rain that is heavy.
const HEAVY: f64 = 7.5;
/// Fog hides what is further than this, in metres.
const FOG: f64 = 1_000.0;
/// Cloud cover above which the sky is covered, in percent.
const COVERED: f64 = 75.0;
/// Below which it is clear, and below which the lower layers leave the sun to be seen.
const CLEAR: f64 = 25.0;

/// What the forecast says of a time, or of several together. `None` is what it does not say.
#[derive(Default)]
struct Seen {
    /// The mean total, low and middle cloud cover.
    cloud: Option<f64>,
    low: Option<f64>,
    middle: Option<f64>,
    /// The most rain, millimetres an hour.
    rain: Option<f64>,
    /// The least visibility, metres.
    visibility: Option<f64>,
    /// Every type of precipitation named.
    types: Vec<PrecipitationType>,
}

impl Seen {
    fn of<'a>(samples: impl Iterator<Item = &'a ForecastSample>) -> Self {
        let mut seen = Self::default();
        let mut sums = [(0.0, 0_u32); 3];
        let layers = [Measure::CloudCover, Measure::LowCloud, Measure::MiddleCloud];
        for sample in samples {
            let amount = |measure| of(sample, measure).and_then(|value| value.amount);
            let number = |measure| match amount(measure) {
                Some(Amount::Number(number)) => Some(number),
                _ => None,
            };
            for (sum, measure) in sums.iter_mut().zip(layers) {
                // The engine gives a part of the sky from 0 to 1; the rules are in percent.
                if let Some(cover) = number(measure).map(|part| part * 100.0) {
                    *sum = (sum.0 + cover, sum.1 + 1);
                }
            }
            if let Some(rate) = number(Measure::Precipitation) {
                // kg/m²/s of water are 3600 mm/h.
                let rate = rate * 3600.0;
                seen.rain = Some(seen.rain.map_or(rate, |most| most.max(rate)));
            }
            if let Some(visibility) = number(Measure::Visibility) {
                let least = seen
                    .visibility
                    .map_or(visibility, |least| least.min(visibility));
                seen.visibility = Some(least);
            }
            if let Some(Amount::Precipitation(kind)) = amount(Measure::PrecipitationType) {
                seen.types.push(kind);
            }
        }
        let [cloud, low, middle] =
            sums.map(|(sum, count)| (count > 0).then(|| sum / f64::from(count)));
        (seen.cloud, seen.low, seen.middle) = (cloud, low, middle);
        seen
    }

    /// The first rule of SPEC-0356, criterion 2, that holds.
    fn sky(&self) -> Option<Sky> {
        let named = |kind| self.types.contains(&kind);
        let below = |cover: Option<f64>| cover.is_some_and(|cover| cover < CLEAR);
        let typed = [
            (PrecipitationType::FreezingRain, Sky::Freezing),
            (PrecipitationType::Snow, Sky::Snow),
            (PrecipitationType::IcePellets, Sky::Pellets),
            (PrecipitationType::Mixed, Sky::Mixed),
        ];
        if let Some((_, sky)) = typed.into_iter().find(|(kind, _)| named(*kind)) {
            return Some(sky);
        }
        match self.rain {
            Some(rate) if rate >= HEAVY => return Some(Sky::Heavy),
            Some(rate) if rate >= RAIN => return Some(Sky::Rain),
            None if named(PrecipitationType::Rain) => return Some(Sky::Rain),
            _ => {}
        }
        if self.visibility.is_some_and(|seen| seen < FOG) {
            return Some(Sky::Fog);
        }
        let cloud = self.cloud?;
        Some(if cloud > COVERED {
            if below(self.low) && below(self.middle) {
                Sky::Veiled
            } else {
                Sky::Cloud
            }
        } else if cloud >= CLEAR {
            Sky::Part
        } else {
            Sky::Clear
        })
    }

    /// The word under an icon, or the cloud cover.
    fn word(&self, sky: Sky) -> String {
        match sky {
            Sky::Freezing => "freezing".to_owned(),
            Sky::Snow => "snow".to_owned(),
            Sky::Pellets => "pellets".to_owned(),
            Sky::Mixed => "sleet".to_owned(),
            Sky::Heavy => "heavy".to_owned(),
            Sky::Rain => "rain".to_owned(),
            Sky::Fog => "fog".to_owned(),
            Sky::Veiled | Sky::Cloud | Sky::Part | Sky::Clear => {
                self.cloud.map_or_else(String::new, |c| format!("{c:.0}%"))
            }
        }
    }

    /// The sky in words, with what measures it.
    fn words(&self, sky: Sky, night: bool) -> String {
        let name = match sky {
            Sky::Freezing => "Freezing rain",
            Sky::Snow => "Snow",
            Sky::Pellets => "Ice pellets",
            Sky::Mixed => "Sleet",
            Sky::Heavy => "Heavy rain",
            Sky::Rain => "Rain",
            Sky::Fog => "Fog",
            Sky::Veiled if night => "Veiled moon",
            Sky::Veiled => "Veiled sun",
            Sky::Cloud => "Cloudy",
            Sky::Part => "Partly cloudy",
            Sky::Clear => "Clear",
        };
        let measured = match sky {
            Sky::Fog => self.visibility.map(|seen| format!("{seen:.0} m")),
            Sky::Veiled | Sky::Cloud | Sky::Part | Sky::Clear => {
                self.cloud.map(|cover| format!("{cover:.0} %"))
            }
            _ => self.rain.map(|rate| format!("{rate:.1} mm/h")),
        };
        measured.map_or_else(
            || name.to_owned(),
            |measured| format!("{name} · {measured}"),
        )
    }
}

/// What a screen says of a forecast that says nothing of rain or of fog, by whether it `has` them:
/// a clear sun would otherwise be taken to mean that there is neither.
fn missing(has: impl Fn(Measure) -> bool) -> String {
    let rain = has(Measure::Precipitation) || has(Measure::PrecipitationType);
    let fog = has(Measure::Visibility);
    match (rain, fog) {
        (true, true) => "",
        (true, false) => "no fog data",
        (false, true) => "no rain data",
        (false, false) => "no rain or fog data",
    }
    .to_owned()
}

/// Whether the sun is below the horizon at `time`; not where its changes are unknown.
fn night(sun: Option<&SunEvents>, time: i64) -> bool {
    let Some(sun) = sun else { return false };
    let mut up = sun.at_start == Daylight::Day;
    for event in sun.events.iter().take_while(|event| event.time <= time) {
        match event.kind {
            SunEventKind::Sunrise => up = true,
            SunEventKind::Sunset => up = false,
            _ => {}
        }
    }
    !up
}

pub(super) fn fill(face: &mut LaneFace, data: &Data, ruler: &Ruler<'_>, now: i64) {
    let times = ruler.times;
    // By the cloud cover, and for a forecast that has none by what else the sky lane reads.
    let measures = [
        Measure::CloudCover,
        Measure::Precipitation,
        Measure::PrecipitationType,
        Measure::Visibility,
    ];
    let Some((measure, chosen)) = measures
        .into_iter()
        .find_map(|measure| Some((measure, chosen(data, times, measure)?)))
    else {
        face.value = unread(data);
        return;
    };
    head(face, &chosen, now);
    let own = |index: usize| {
        data.forecasts
            .get(index)?
            .iter()
            .find(|sample| sample.dataset == chosen.dataset)
    };
    let view = times.at(times.view).and_then(own);
    face.note = missing(|measure| {
        let has = |sample| of(sample, measure).is_some_and(|value| value.amount.is_some());
        let anywhere = (0..times.all.len()).filter_map(own).any(has);
        let clouded = view.is_some_and(|sample| {
            of(sample, Measure::CloudCover).is_some_and(|value| value.amount.is_some())
        });
        anywhere && (!clouded || view.is_some_and(has))
    });
    let seen = Seen::of(view.into_iter());
    face.value = match seen.sky() {
        Some(sky) => seen.words(sky, night(data.sun.as_ref(), times.view)),
        None => super::absent(view, measure),
    };
    hatch_past(face, ruler, |index| {
        own(index).and_then(|sample| of(sample, measure))
    });

    if face.drawing == Drawing::Curve {
        face.curve = ruler.curve(0.0, 100.0, |index| Seen::of(own(index).into_iter()).cloud);
        return;
    }
    // An icon stands for the time from halfway to one neighbour to halfway to the other.
    let half = times.symbol_step / 2;
    let [mut ink, mut sun, mut wet] = [Pen::default(), Pen::default(), Pen::default()];
    for &time in &times.symbols {
        let from = times
            .all
            .partition_point(|&t| t < time.saturating_sub(half));
        let to = times
            .all
            .partition_point(|&t| t < time.saturating_add(half));
        // Only where the forecast reaches this time: its neighbours do not stand in for it.
        let here = times.at(time).and_then(own);
        if !here.is_some_and(|sample| sample.values.iter().any(|v| v.amount.is_some())) {
            continue;
        }
        // The view time is read besides the even steps, and would weigh in the mean.
        let even = |index: &usize| {
            times
                .all
                .get(*index)
                .is_some_and(|t| t.rem_euclid(times.step) == 0)
        };
        let seen = Seen::of((from..to).filter(even).filter_map(own));
        let Some(sky) = seen.sky() else { continue };
        let x = ruler.x(time);
        let night = night(data.sun.as_ref(), time);
        paths::sky(&mut ink, &mut sun, &mut wet, x, sky, night);
        face.numbers.push((x, seen.word(sky)));
    }
    face.lines = ink.into_commands();
    face.sun = sun.into_commands();
    face.wet = wet.into_commands();
}
