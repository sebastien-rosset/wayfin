//! What a receiver says of its satellites and its texts (SPEC-0181). Pure.

use std::time::Duration;

use engine_api::{Satellite, SatelliteSystem, SkyReport};

use crate::n2k::typed::{GnssSystem, SatelliteStatus, Typed, typed};
use crate::nmea0183::assemble::{self, Limits};
use crate::nmea0183::message::{Assembled, GsvAssembler, TextAssembler};
use crate::nmea0183::parse::{Gsa, Gsv, Txt};

/// The GPS numbers that are augmentation satellites.
const SBAS: std::ops::RangeInclusive<u16> = 33..=64;
/// The numbers of GLONASS where no talker says it.
const GLONASS: std::ops::RangeInclusive<u16> = 65..=96;

/// The sentences that come in several parts.
#[derive(Debug)]
pub(super) struct Parts {
    satellites: GsvAssembler,
    texts: TextAssembler,
}

impl Default for Parts {
    fn default() -> Self {
        Self {
            satellites: GsvAssembler::new(Limits::default()),
            texts: TextAssembler::new(assemble::Limits::default()),
        }
    }
}

/// What one part gave.
pub(super) enum Part<T> {
    Whole(T),
    Waiting,
    Invalid,
}

fn system(talker: &str, number: u16) -> Option<SatelliteSystem> {
    match talker {
        "GP" if SBAS.contains(&number) => Some(SatelliteSystem::Sbas),
        "GP" => Some(SatelliteSystem::Gps),
        "GL" => Some(SatelliteSystem::Glonass),
        "GA" => Some(SatelliteSystem::Galileo),
        "GB" | "BD" => Some(SatelliteSystem::BeiDou),
        "GQ" => Some(SatelliteSystem::Qzss),
        "GI" => Some(SatelliteSystem::Navic),
        _ => GLONASS
            .contains(&number)
            .then_some(SatelliteSystem::Glonass),
    }
}

/// The satellites a GSA says the fix uses, by constellation; none for one that names none.
///
/// Without a system identifier (before NMEA 4.11) the talker says whose numbers they are, and for a
/// talker of several constellations their range.
pub(super) fn used(gsa: &Gsa) -> Vec<SkyReport> {
    let named = gsa.system_id.and_then(|id| match id {
        1 => Some(SatelliteSystem::Gps),
        2 => Some(SatelliteSystem::Glonass),
        3 => Some(SatelliteSystem::Galileo),
        4 => Some(SatelliteSystem::BeiDou),
        5 => Some(SatelliteSystem::Qzss),
        6 => Some(SatelliteSystem::Navic),
        _ => None,
    });
    let named = named.or(match gsa.talker.as_str() {
        "GL" => Some(SatelliteSystem::Glonass),
        "GA" => Some(SatelliteSystem::Galileo),
        "GB" | "BD" => Some(SatelliteSystem::BeiDou),
        "GQ" => Some(SatelliteSystem::Qzss),
        "GI" => Some(SatelliteSystem::Navic),
        _ => None,
    });
    let mut by_system: Vec<(Option<SatelliteSystem>, Vec<u16>)> = Vec::new();
    for &number in &gsa.satellites {
        let system = named.or_else(|| match number {
            1..=64 => Some(SatelliteSystem::Gps),
            _ => GLONASS
                .contains(&number)
                .then_some(SatelliteSystem::Glonass),
        });
        match by_system.iter_mut().find(|(s, _)| *s == system) {
            Some((_, numbers)) => numbers.push(number),
            None => by_system.push((system, vec![number])),
        }
    }
    by_system
        .into_iter()
        .map(|(system, numbers)| SkyReport::Used { system, numbers })
        .collect()
}

impl Parts {
    pub(super) fn satellites(&mut self, at: Duration, gsv: Gsv) -> Part<SkyReport> {
        match self.satellites.push(at, gsv) {
            Assembled::Complete(view) => {
                let talker = view.talker.as_str();
                let satellites = view
                    .satellites
                    .iter()
                    .filter_map(|s| {
                        let number = s.id?;
                        Some(Satellite {
                            system: system(talker, number),
                            number,
                            elevation: s.elevation,
                            azimuth: s.azimuth,
                            snr_db: s.snr_db,
                            used: None,
                        })
                    })
                    .collect();
                let set = format!("{talker}{}", view.signal_id.as_deref().unwrap_or_default());
                Part::Whole(SkyReport::InView { set, satellites })
            }
            Assembled::Pending => Part::Waiting,
            Assembled::Rejected(_) | Assembled::Inconsistent => Part::Invalid,
        }
    }

    pub(super) fn text(&mut self, at: Duration, txt: Txt) -> Part<Option<String>> {
        match self.texts.push(at, txt) {
            Assembled::Complete(text) => Part::Whole(text.text),
            Assembled::Pending => Part::Waiting,
            Assembled::Rejected(_) | Assembled::Inconsistent => Part::Invalid,
        }
    }
}

/// What PGN 129540 says of the satellites.
pub(super) fn in_view_2000(payload: &[u8]) -> Option<SkyReport> {
    let Some(Typed::SatellitesInView(view)) = typed(129_540, payload) else {
        return None;
    };
    let satellites = view
        .satellites
        .iter()
        .filter_map(|s| {
            let number = u16::from(s.prn?);
            Some(Satellite {
                system: match s.system {
                    Some(GnssSystem::Gps) if SBAS.contains(&number) => Some(SatelliteSystem::Sbas),
                    Some(GnssSystem::Gps) => Some(SatelliteSystem::Gps),
                    Some(GnssSystem::Glonass) => Some(SatelliteSystem::Glonass),
                    Some(GnssSystem::Galileo) => Some(SatelliteSystem::Galileo),
                    Some(GnssSystem::BeiDou) => Some(SatelliteSystem::BeiDou),
                    Some(GnssSystem::Qzss) => Some(SatelliteSystem::Qzss),
                    // The message itself names none, so the numbers say it, as in NMEA 0183.
                    None => match number {
                        1..=32 => Some(SatelliteSystem::Gps),
                        _ if SBAS.contains(&number) => Some(SatelliteSystem::Sbas),
                        _ => GLONASS
                            .contains(&number)
                            .then_some(SatelliteSystem::Glonass),
                    },
                },
                number,
                elevation: s.elevation,
                azimuth: s.azimuth,
                snr_db: s.snr,
                used: s.status.map(|status| {
                    matches!(status, SatelliteStatus::Used | SatelliteStatus::UsedDiff)
                }),
            })
        })
        .collect();
    Some(SkyReport::InView {
        set: "129540".to_owned(),
        satellites,
    })
}
