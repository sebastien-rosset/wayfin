//! What an NMEA 2000 AIS message says about the station that sent it (SPEC-0072).

use engine_api::KindReport;
use engine_api::Replaces;
use engine_api::StaticReport;
use engine_api::TargetReport;
use engine_api::{Aid, Arrival, Kind, Motion, Size, Static, TurnRate, Voyage};

use super::{
    OFTEN, SELDOM, Said, class_a_fresh_for, class_b_fresh_for, fix, known, long_range_motion,
    motion, safety, safety_broadcast, size, status, text, timed,
};
use crate::n2k::Message;
use crate::n2k::typed::{AisDimensions, Typed, UtcStamp, ais_transmitted, typed};
use crate::nmea0183::ais::{Dimensions, Mmsi, NavStatus, TimeStamp};

/// Whether this PGN is an AIS message that fills targets.
pub fn is_ais(pgn: u32) -> bool {
    matches!(
        pgn,
        129_038
            ..=129_041
                | 129_793
                | 129_794
                | 129_795
                | 129_797
                | 129_798
                | 129_801
                | 129_802
                | 129_809
                | 129_810
                | 129_813
    )
}

/// What a message says; `None` when it has no MMSI or is no AIS message.
pub fn said_n2k(message: &Message) -> Option<Said> {
    if !is_ais(message.pgn) {
        return None;
    }
    let value = typed(message.pgn, &message.data)?;
    let (mmsi, report) = target(&value)?;
    if ais_transmitted(message.pgn, &message.data) {
        // Only a position report of a ship says which MMSI is the own one, as for a VDO.
        return Some(match message.pgn {
            129_038..=129_040 => Said::OwnMmsi(mmsi.0),
            _ => Said::Nothing,
        });
    }
    Some(Said::Target {
        mmsi: mmsi.0,
        report: Box::new(report),
    })
}

fn target(value: &Typed) -> Option<(Mmsi, TargetReport)> {
    let mut report = TargetReport::default();
    let mmsi = match value {
        // It says nothing about its sender, except that it is there.
        Typed::AisBinary(m) => m.header.mmsi?,
        Typed::AisClassAPosition(m) => {
            let mmsi = m.header.mmsi?;
            let status_sent = m.nav_status.unwrap_or(NavStatus::Undefined);
            report.kind = Some(KindReport::Is(Kind::ClassA));
            report.motion = Some(timed(
                motion(Motion {
                    position: m.position,
                    speed: m.speed,
                    course: m.course,
                    heading: m.heading,
                    turn_rate: m.rate_of_turn.map(TurnRate::Rate),
                    status: status(status_sent),
                    high_accuracy: m.high_accuracy == Some(true),
                    fix: m.time_stamp.and_then(fix),
                    ..Motion::new(class_a_fresh_for(mmsi.0, status_sent, m.speed))
                }),
                m.time_stamp.unwrap_or(TimeStamp::NotAvailable),
            ));
            mmsi
        }
        Typed::AisClassBPosition(m) => {
            let mmsi = m.header.mmsi?;
            let carrier_sense = m.carrier_sense == Some(true);
            report.kind = Some(KindReport::Is(Kind::ClassB));
            report.motion = Some(timed(
                motion(Motion {
                    position: m.position,
                    speed: m.speed,
                    course: m.course,
                    heading: m.heading,
                    high_accuracy: m.high_accuracy == Some(true),
                    fix: m.time_stamp.and_then(fix),
                    ..Motion::new(class_b_fresh_for(mmsi.0, m.speed, carrier_sense))
                }),
                m.time_stamp.unwrap_or(TimeStamp::NotAvailable),
            ));
            mmsi
        }
        Typed::AisClassBExtended(m) => {
            let mmsi = m.header.mmsi?;
            report.kind = Some(KindReport::Is(Kind::ClassB));
            report.motion = Some(timed(
                motion(Motion {
                    position: m.position,
                    speed: m.speed,
                    course: m.course,
                    heading: m.heading,
                    high_accuracy: m.high_accuracy == Some(true),
                    fix: m.time_stamp.and_then(fix),
                    ..Motion::new(class_b_fresh_for(mmsi.0, m.speed, false))
                }),
                m.time_stamp.unwrap_or(TimeStamp::NotAvailable),
            ));
            report.name = Some(text(&m.name));
            report.data = Some(StaticReport {
                data: Static {
                    ship_type: m.ship_type.and_then(known),
                    size: vessel_size(m.dimensions),
                    ..Static::default()
                },
                has_call_sign: false,
            });
            mmsi
        }
        Typed::AisAtonReport(m) => {
            let mmsi = m.header.mmsi?;
            report.kind = Some(KindReport::Is(Kind::AidToNavigation));
            report.motion = Some(timed(
                motion(Motion {
                    position: m.position,
                    high_accuracy: m.high_accuracy == Some(true),
                    fix: m.time_stamp.and_then(fix),
                    ..Motion::new(SELDOM)
                }),
                m.time_stamp.unwrap_or(TimeStamp::NotAvailable),
            ));
            report.name = Some(text(&m.name));
            report.data = Some(StaticReport {
                data: Static {
                    size: vessel_size(AisDimensions {
                        length: m.length,
                        beam: m.beam,
                        from_starboard: m.from_starboard_edge,
                        from_bow: m.from_north_edge,
                    }),
                    ..Static::default()
                },
                has_call_sign: true,
            });
            report.aid = Some(Aid {
                aid_type: m.aton_type.unwrap_or(0),
                off_position: m.off_position,
                virtual_aid: m.virtual_aton,
                station: None,
                status: None,
            });
            mmsi
        }
        Typed::AisUtcReport(m) => {
            let answer = m.header.message_type == Some(11);
            if !answer {
                report.kind = Some(KindReport::Is(Kind::BaseStation));
            }
            let mut found = motion(Motion {
                position: m.position,
                high_accuracy: m.high_accuracy == Some(true),
                ..Motion::new(OFTEN)
            });
            if answer {
                found.replaces = Replaces::NotFresh;
            }
            report.motion = Some(found);
            m.header.mmsi?
        }
        Typed::AisClassAStatic(m) => {
            report.kind = Some(KindReport::Perhaps(Kind::ClassA));
            report.name = Some(text(&m.name));
            report.data = Some(StaticReport {
                data: Static {
                    ship_type: m.ship_type.and_then(known),
                    call_sign: text(&m.call_sign),
                    imo: m.imo_number.filter(|imo| *imo != 0),
                    size: vessel_size(m.dimensions),
                },
                has_call_sign: true,
            });
            report.voyage = Some(Voyage {
                destination: text(&m.destination),
                arrival: arrival(m.eta),
                draught: m.draft.filter(|draught| *draught > 0.0),
            });
            m.header.mmsi?
        }
        Typed::AisClassBStaticA(m) => {
            report.name = Some(text(&m.name));
            m.header.mmsi?
        }
        Typed::AisClassBStaticB(m) => {
            let mmsi = m.header.mmsi?;
            // An auxiliary craft (98MIDxxxx) says its mother ship where others say their size.
            let auxiliary = mmsi.0 / 10_000_000 == 98;
            report.data = Some(StaticReport {
                data: Static {
                    ship_type: m.ship_type.and_then(known),
                    call_sign: text(&m.call_sign),
                    imo: None,
                    size: if auxiliary {
                        m.mothership.map(|ship| Size::MotherShip(ship.0))
                    } else {
                        vessel_size(m.dimensions)
                    },
                },
                has_call_sign: true,
            });
            mmsi
        }
        Typed::AisSarPosition(m) => {
            let mmsi = m.header.mmsi?;
            report.kind = Some(KindReport::Is(Kind::Aircraft));
            report.motion = Some(timed(
                motion(Motion {
                    position: m.position,
                    speed: m.speed,
                    course: m.course,
                    altitude: m.altitude,
                    high_accuracy: m.high_accuracy == Some(true),
                    fix: m.time_stamp.and_then(fix),
                    ..Motion::new(OFTEN)
                }),
                m.time_stamp.unwrap_or(TimeStamp::NotAvailable),
            ));
            mmsi
        }
        Typed::AisAddressedSafety(m) => {
            // A text is not lost for want of its destination, and it must not read as one for
            // everybody: MMSI 0 is no station (Decision 5).
            report.safety = safety(&m.text, Some(m.destination.map_or(0, |to| to.0)));
            m.header.mmsi?
        }
        Typed::AisSafetyBroadcast(m) => {
            let mmsi = m.header.mmsi?;
            safety_broadcast(&mut report, mmsi, m.text.as_deref());
            mmsi
        }
        Typed::AisLongRange(m) => {
            report.motion = Some(long_range_motion(
                Motion {
                    position: m.position,
                    speed: m.speed,
                    course: m.course,
                    status: status(m.nav_status.unwrap_or(NavStatus::Undefined)),
                    high_accuracy: m.high_accuracy == Some(true),
                    ..Motion::new(SELDOM)
                },
                m.current_position == Some(true),
            ));
            m.header.mmsi?
        }
        _ => return None,
    };
    Some((mmsi, report))
}

/// The size from the length, the beam and the offsets of the reference point (SPEC-0072).
fn vessel_size(d: AisDimensions) -> Option<Size> {
    let (length, beam) = (d.length?, d.beam?);
    // Without a usable offset the reference point is unknown: nothing to the bow or to port.
    let (bow, starboard) = match (d.from_bow, d.from_starboard) {
        (Some(bow), Some(starboard)) if bow <= length && starboard <= beam => (bow, starboard),
        _ => (0.0, beam),
    };
    let metres = |value: f64| value.round() as u16;
    size(Dimensions {
        to_bow: metres(bow),
        to_stern: metres(length - bow),
        to_port: metres(beam - starboard),
        to_starboard: metres(starboard),
    })
}

/// The month, day, hour and minute of a date and time of the bus.
fn arrival(stamp: UtcStamp) -> Arrival {
    let date = stamp.days.map(|days| month_and_day(u64::from(days)));
    // A leap second stays in the last minute of its day.
    let minutes = stamp
        .seconds
        .map(|seconds| (seconds.min(86_399.0) / 60.0) as u32);
    Arrival {
        month: date.map(|(month, _)| month),
        day: date.map(|(_, day)| day),
        hour: minutes.map(|minutes| (minutes / 60) as u8),
        minute: minutes.map(|minutes| (minutes % 60) as u8),
    }
}

/// The month and day of a day since 1970-01-01, counted in years that start in March, which puts the
/// leap day last.
fn month_and_day(days: u64) -> (u8, u8) {
    // Days since 0000-03-01, within its era of 400 years.
    let of_era = (days + 719_468) % 146_097;
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let from_march = (5 * of_year + 2) / 153;
    let day = of_year - (153 * from_march + 2) / 5 + 1;
    let month = if from_march < 10 {
        from_march + 3
    } else {
        from_march - 9
    };
    (month as u8, day as u8)
}

#[cfg(test)]
mod tests;
