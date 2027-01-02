//! The time zone and the day and night layers of one window (SPEC-0318), apart from any toolkit.

use std::path::Path;
use std::rc::Rc;

use engine_api::{
    Area, ChartPicture, DisplayZone, LightArea, LocalTime, LocalTimes, Palette, Position,
    SunEvents, SunTimes, UpdateError, Updated, When, WhenError, Zone, ZoneFileStatus, ZoneMap,
    ZoneMaps, ZoneUpdate,
};
use mapview::{Camera, layers};

/// How long a reading of the layers stands while the view time moves, in milliseconds.
const ZONES_STAND: i64 = 900_000;
const LIGHT_STANDS: i64 = 60_000;
/// How far ahead the next change of the light is looked for.
const AHEAD: i64 = 3 * 86_400_000;

/// What the layers and the slider ask about time.
pub(crate) trait Times: LocalTimes + ZoneMaps + ZoneUpdate {}

impl<T: LocalTimes + ZoneMaps + ZoneUpdate> Times for T {}

/// The one local time of a window, which the slider and the layers share, so that a new display
/// zone is seen by both.
#[derive(Clone)]
pub(crate) struct Clock(pub Rc<dyn Times>);

impl LocalTimes for Clock {
    fn display_zone(&self) -> DisplayZone {
        self.0.display_zone()
    }
    fn instant(&self, when: &When) -> Result<i64, WhenError> {
        self.0.instant(when)
    }
    fn time_in(&self, zone: &Zone, when: &When) -> Result<LocalTime, WhenError> {
        self.0.time_in(zone, when)
    }
    fn now(&self) -> Option<i64> {
        self.0.now()
    }
    fn zone_file(&self) -> ZoneFileStatus {
        self.0.zone_file()
    }
}

impl ZoneUpdate for Clock {
    fn update_zone_file(&self) -> Result<Updated, UpdateError> {
        self.0.update_zone_file()
    }
    fn set_display_zone(&self, zone: &str) -> Result<(), String> {
        self.0.set_display_zone(zone)
    }
}

/// The card of a tapped place.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Card {
    /// What it says; empty when there is no card.
    pub lines: Vec<String>,
    /// The zone that its button makes the boat's clock; none without the time zone layer.
    pub zone: Option<String>,
}

/// The layers of one window and what was last read for them.
pub(crate) struct Layers {
    pub zones: bool,
    pub light: bool,
    clock: Option<Clock>,
    sun: Box<dyn SunTimes>,
    zone_map: Option<(Area, i64, ZoneMap)>,
    light_areas: Option<(i64, Vec<LightArea>)>,
    /// The instant shown; none when the date is not known.
    at: Option<i64>,
    /// Why a layer could not be read.
    problem: Option<String>,
    tapped: Option<Position>,
}

impl Layers {
    pub(crate) fn new(data: &Path, clock: Option<Clock>) -> Self {
        Self {
            zones: false,
            light: false,
            clock,
            sun: Box::new(engine::sun_times(data)),
            zone_map: None,
            light_areas: None,
            at: None,
            problem: None,
            tapped: None,
        }
    }

    /// Reads what the layers that are on draw over `area` at the instant `at`, when it has
    /// changed. Whether anything did.
    pub(crate) fn read(&mut self, area: &Area, at: Option<i64>) -> bool {
        // The times that are written change each minute, whatever is read anew.
        let minute = |at: Option<i64>| at.map(|at| at.div_euclid(60_000));
        let mut changed = (self.zones || self.light) && minute(self.at) != minute(at);
        self.at = at;
        let Some(at) = at else {
            return changed;
        };
        if let (true, Some(clock)) = (self.zones, &self.clock) {
            let stamp = at.div_euclid(ZONES_STAND);
            let held = self
                .zone_map
                .as_ref()
                .is_some_and(|(held, when, _)| held == area && *when == stamp);
            if !held {
                changed = true;
                match clock.0.zone_map(area, &When::Utc(at)) {
                    Ok(map) => {
                        self.zone_map = Some((*area, stamp, map));
                        self.problem = None;
                    }
                    Err(why) => {
                        self.zone_map = None;
                        self.problem = Some(why.to_string());
                    }
                }
            }
        }
        if self.light {
            let stamp = at.div_euclid(LIGHT_STANDS);
            if self
                .light_areas
                .as_ref()
                .is_none_or(|(when, _)| *when != stamp)
            {
                changed = true;
                match self.sun.light_areas(&When::Utc(at)) {
                    Ok(areas) => self.light_areas = Some((stamp, areas)),
                    Err(why) => {
                        self.light_areas = None;
                        self.problem = Some(why.to_string());
                    }
                }
            }
        }
        changed
    }

    /// Seconds the boat's clock is ahead of UTC at the instant shown.
    fn clock_offset(&self, at: i64) -> i32 {
        let Some(clock) = &self.clock else { return 0 };
        let zone = clock.display_zone();
        match zone.zone {
            Some(name) => clock
                .time_in(&Zone::Named(name), &When::Utc(at))
                .map_or(0, |local| local.offset),
            None => zone.offset.unwrap_or(0),
        }
    }

    /// Puts the layers that are on over a picture of the map.
    pub(crate) fn draw(&self, picture: &mut ChartPicture, camera: &Camera, scale: f64) {
        let Some(at) = self.at else { return };
        let names = layers::written(picture);
        let mut shapes = Vec::new();
        if let (true, Some((_, areas))) = (self.light, &self.light_areas) {
            shapes.extend(layers::light_shapes(camera, areas, Palette::Day, scale));
        }
        if let (true, Some((_, _, map))) = (self.zones, &self.zone_map) {
            let clock = self.clock_offset(at);
            let words: Vec<_> = map
                .labels
                .iter()
                .map(|label| layers::words(label, at, clock))
                .collect();
            shapes.extend(layers::zone_shapes(
                camera,
                map,
                &words,
                &names,
                Palette::Day,
                scale,
            ));
        }
        layers::put_over(picture, shapes);
    }

    /// What is to be said of the layers that are on; empty when there is nothing.
    pub(crate) fn note(&self, camera: &Camera) -> String {
        if !(self.zones || self.light) {
            return String::new();
        }
        if self.at.is_none() {
            return "The date is not known".to_owned();
        }
        if let Some(problem) = &self.problem {
            return problem.clone();
        }
        let mut notes = Vec::new();
        if let (true, Some((_, _, map))) = (self.zones, &self.zone_map) {
            notes.extend(layers::everywhere(camera, map));
        }
        if let (true, Some((_, areas))) = (self.light, &self.light_areas)
            && layers::all_day(camera, areas)
        {
            notes.push("Daylight everywhere in view".to_owned());
        }
        notes.join(" · ")
    }

    /// The credit of the zone map, once it has been read; empty before.
    pub(crate) fn credit(&self) -> &str {
        self.zone_map.as_ref().map_or("", |(_, _, map)| &map.credit)
    }

    pub(crate) fn tap(&mut self, place: Option<Position>) {
        self.tapped = place;
    }

    /// Whether a place has been asked about and its card not put away.
    pub(crate) fn card_open(&self) -> bool {
        self.tapped.is_some()
    }

    /// The card of the tapped place, for the layers that are on.
    pub(crate) fn card(&self) -> Card {
        let (Some(place), Some(at), Some(clock)) = (self.tapped, self.at, &self.clock) else {
            return Card::default();
        };
        let mut card = Card::default();
        let offset = self.clock_offset(at);
        if self.zones
            && let Ok(there) = clock.time_in(&Zone::At(place), &When::Utc(at))
        {
            let change = clock
                .0
                .next_zone_change(place, &When::Utc(at))
                .ok()
                .flatten();
            card.lines.extend(layers::zone_card(
                &there.zone,
                at,
                there.offset,
                offset,
                change,
            ));
            card.zone = Some(there.zone);
        }
        if self.light
            && let Ok(SunEvents { at_start, events }) =
                self.sun
                    .sun_events(place, &When::Utc(at), &When::Utc(at.saturating_add(AHEAD)))
        {
            let next = events
                .first()
                .map(|event| (event.kind, event.time, self.clock_offset(event.time)));
            card.lines
                .extend(layers::light_card(at_start, at, offset, next));
        }
        card
    }
}

#[cfg(test)]
mod tests;
