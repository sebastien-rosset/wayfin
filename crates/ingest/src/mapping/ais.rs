//! What an AIS message says about the station that sent it (SPEC-0066).
//!
//! [`said`] turns a decoded message into the [`TargetReport`] of the store. The table of the spec is the
//! `match` in it: every type is named, so a new one cannot be forgotten. Pure: nothing here reads a
//! clock or keeps anything.

mod n2k;

pub use n2k::{is_ais, said_n2k};

use std::time::Duration;

use engine_api::ExtentReport;
use engine_api::KindReport;
use engine_api::MotionReport;
use engine_api::Replaces;
use engine_api::SafetyText;
use engine_api::StaticReport;
use engine_api::TargetReport;
use engine_api::{
    Aid, AidStation, AidStatus, Arrival, BeaconState, DistressBeacon, Fix, Kind, Motion,
    NavigationStatus, Size, Static, TurnRate, Voyage,
};
use engine_api::{AidCourse as Course, AidLine, Extent};

use crate::nmea0183::ais::{
    self, AidCourse, AidExtent, AidLineKind, AisMessage, ClassBStaticPart, Dimensions, Mmsi,
    NavStatus, RateOfTurn, TimeStamp, VesselSize,
};
use crate::nmea0183::parse::{KNOT, Talker};

/// What the store is told for one message.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// Another station said this about itself; an empty report says only that it was heard.
    Target {
        /// The station.
        mmsi: u32,
        /// What it said.
        report: Box<TargetReport>,
    },
    /// The own transponder sends this MMSI.
    OwnMmsi(u32),
    /// Nothing that concerns the targets.
    Nothing,
}

/// Three reporting intervals of at most 10 s, and never less than a minute (tables 1 and 2 of ITU-R
/// M.1371).
const OFTEN: Duration = Duration::from_secs(60);
/// Three intervals of 30 s.
const SOMETIMES: Duration = Duration::from_secs(90);
/// Three intervals of a minute: a distress beacon.
const BEACON: Duration = Duration::from_secs(3 * 60);
/// Three intervals of 3 minutes: what does not move, and the long range message.
const SELDOM: Duration = Duration::from_secs(9 * 60);

/// What a message says. `own` is true for one that the own transponder sent (VDO), and `talker` is that
/// of its sentences.
pub fn said(message: &AisMessage, own: bool, talker: Talker) -> Said {
    if own {
        return own_mmsi(message, talker);
    }
    let mut report = TargetReport::default();
    let mmsi = match message {
        AisMessage::PositionReport(m) => {
            report.kind = Some(KindReport::Is(Kind::ClassA));
            report.motion = Some(timed(
                motion(Motion {
                    position: m.position,
                    speed: m.speed,
                    course: m.course,
                    heading: m.heading,
                    turn_rate: m.rate_of_turn.map(turn_rate),
                    status: status(m.status),
                    high_accuracy: m.high_accuracy,
                    fix: fix(m.time_stamp),
                    ..Motion::new(class_a_fresh_for(m.header.mmsi.0, m.status, m.speed))
                }),
                m.time_stamp,
            ));
            m.header.mmsi
        }
        AisMessage::BaseStation(m) => {
            let answer = m.header.message_type == 11;
            if !answer {
                report.kind = Some(KindReport::Is(Kind::BaseStation));
            }
            let mut found = motion(Motion {
                position: m.position,
                high_accuracy: m.high_accuracy,
                ..Motion::new(OFTEN)
            });
            if answer {
                found.replaces = Replaces::NotFresh;
            }
            report.motion = Some(found);
            m.header.mmsi
        }
        AisMessage::StaticAndVoyage(m) => {
            report.kind = Some(KindReport::Perhaps(Kind::ClassA));
            report.name = Some(text(&m.name));
            report.data = Some(StaticReport {
                data: Static {
                    ship_type: known(m.ship_type),
                    call_sign: text(&m.call_sign),
                    imo: (m.imo != 0).then_some(m.imo),
                    size: size(m.dimensions),
                },
                has_call_sign: true,
            });
            report.voyage = Some(Voyage {
                destination: text(&m.destination),
                arrival: Arrival {
                    month: m.eta.month,
                    day: m.eta.day,
                    hour: m.eta.hour,
                    minute: m.eta.minute,
                },
                draught: (m.draught > 0.0).then_some(m.draught),
            });
            m.header.mmsi
        }
        AisMessage::ClassBPosition(m) => {
            report.kind = Some(KindReport::Is(Kind::ClassB));
            report.motion = Some(timed(
                motion(Motion {
                    position: m.position,
                    speed: m.speed,
                    course: m.course,
                    heading: m.heading,
                    high_accuracy: m.high_accuracy,
                    fix: fix(m.time_stamp),
                    ..Motion::new(class_b_fresh_for(m.header.mmsi.0, m.speed, m.carrier_sense))
                }),
                m.time_stamp,
            ));
            m.header.mmsi
        }
        AisMessage::ClassBExtended(m) => {
            report.kind = Some(KindReport::Is(Kind::ClassB));
            report.motion = Some(timed(
                motion(Motion {
                    position: m.position,
                    speed: m.speed,
                    course: m.course,
                    heading: m.heading,
                    high_accuracy: m.high_accuracy,
                    fix: fix(m.time_stamp),
                    ..Motion::new(class_b_fresh_for(m.header.mmsi.0, m.speed, false))
                }),
                m.time_stamp,
            ));
            report.name = Some(text(&m.name));
            report.data = Some(StaticReport {
                data: Static {
                    ship_type: known(m.ship_type),
                    size: size(m.dimensions),
                    ..Static::default()
                },
                has_call_sign: false,
            });
            m.header.mmsi
        }
        AisMessage::AidToNavigation(m) => {
            report.kind = Some(KindReport::Is(Kind::AidToNavigation));
            report.motion = Some(timed(
                motion(Motion {
                    position: m.position,
                    high_accuracy: m.high_accuracy,
                    fix: fix(m.time_stamp),
                    ..Motion::new(SELDOM)
                }),
                m.time_stamp,
            ));
            report.name = Some(text(&m.name));
            report.data = Some(StaticReport {
                data: Static {
                    size: size(m.dimensions),
                    ..Static::default()
                },
                has_call_sign: true,
            });
            report.aid = Some(Aid {
                aid_type: m.aid_type,
                off_position: m.off_position,
                virtual_aid: Some(m.virtual_aid),
                station: None,
                status: None,
            });
            m.header.mmsi
        }
        AisMessage::SlotAidToNavigation(m) => {
            report.kind = Some(KindReport::Is(Kind::AidToNavigation));
            report.motion = Some(mobile_aid_motion(m));
            report.aid = Some(Aid {
                aid_type: m.aid_type,
                off_position: None,
                virtual_aid: None,
                station: Some(aid_station(m.station)),
                status: Some(aid_status(m.status)),
            });
            report.extent = extent(m);
            m.header.mmsi
        }
        AisMessage::ClassBStatic(m) => {
            match &m.part {
                ClassBStaticPart::A { name } => report.name = Some(text(name)),
                ClassBStaticPart::B {
                    ship_type,
                    call_sign,
                    size: vessel,
                    ..
                } => {
                    report.data = Some(StaticReport {
                        data: Static {
                            ship_type: known(*ship_type),
                            call_sign: text(call_sign),
                            imo: None,
                            size: match vessel {
                                VesselSize::Dimensions(dimensions) => size(*dimensions),
                                VesselSize::MotherShip(ship) => Some(Size::MotherShip(ship.0)),
                            },
                        },
                        has_call_sign: true,
                    });
                }
            }
            m.header.mmsi
        }
        AisMessage::LongRange(m) => {
            report.motion = Some(long_range_motion(
                Motion {
                    position: m.position,
                    speed: m.speed,
                    course: m.course,
                    status: status(m.status),
                    high_accuracy: m.high_accuracy,
                    ..Motion::new(SELDOM)
                },
                m.current_position,
            ));
            m.header.mmsi
        }
        AisMessage::SarAircraft(m) => {
            report.kind = Some(KindReport::Is(Kind::Aircraft));
            report.motion = Some(timed(
                motion(Motion {
                    position: m.position,
                    speed: m.speed,
                    course: m.course,
                    altitude: m.altitude,
                    high_accuracy: m.high_accuracy,
                    fix: fix(m.time_stamp),
                    ..Motion::new(OFTEN)
                }),
                m.time_stamp,
            ));
            m.header.mmsi
        }
        AisMessage::SafetyBroadcast(m) => {
            safety_broadcast(&mut report, m.header.mmsi, m.text.as_deref());
            m.header.mmsi
        }
        // These say nothing about their sender, except that it is there.
        AisMessage::Binary(m) => m.header.mmsi,
        AisMessage::UtcInquiry(m) => m.header.mmsi,
        AisMessage::AddressedSafety(m) => {
            report.safety = safety(&m.text, Some(m.addressed.destination.0));
            m.header.mmsi
        }
        AisMessage::DgnssBroadcast(m) => m.header.mmsi,
        AisMessage::Acknowledge(m) => m.header.mmsi,
        AisMessage::Interrogation(m) => m.header.mmsi,
        AisMessage::AssignmentCommand(m) => m.header.mmsi,
        AisMessage::LinkManagement(m) => m.header.mmsi,
        AisMessage::ChannelManagement(m) => m.header.mmsi,
        AisMessage::GroupAssignment(m) => m.header.mmsi,
        AisMessage::SlotBinary(m) => m.header.mmsi,
        // Not a type of the standard: nobody knows whether the number is an MMSI.
        AisMessage::Other(_) => return Said::Nothing,
    };
    Said::Target {
        mmsi: mmsi.0,
        report: Box::new(report),
    }
}

/// The MMSI that the own transponder gives with its position. A base station sends VDO sentences too,
/// also of other ships.
fn own_mmsi(message: &AisMessage, talker: Talker) -> Said {
    let mmsi = match message {
        AisMessage::PositionReport(m) => m.header.mmsi,
        AisMessage::ClassBPosition(m) => m.header.mmsi,
        AisMessage::ClassBExtended(m) => m.header.mmsi,
        _ => return Said::Nothing,
    };
    if talker.as_str() == "BS" {
        return Said::Nothing;
    }
    Said::OwnMmsi(mmsi.0)
}

fn motion(motion: Motion) -> MotionReport {
    MotionReport {
        motion,
        outdated: false,
        second: None,
        replaces: Replaces::Always,
    }
}

/// The motion of a long range report: coarse, and outdated unless it is known to be current.
fn long_range_motion(motion: Motion, current: bool) -> MotionReport {
    MotionReport {
        motion: Motion {
            coarse: true,
            ..motion
        },
        outdated: !current,
        second: None,
        replaces: Replaces::Coarse,
    }
}

/// What a type 14 message says: from any other station than a beacon it is a safety text, and so is a
/// text of a beacon that says no state.
fn safety_broadcast(report: &mut TargetReport, mmsi: Mmsi, text: Option<&str>) {
    let state = ais::BeaconState::said(mmsi, text);
    let distress = DistressBeacon::of(mmsi.0).is_some();
    if !distress || state.is_none() {
        report.safety = safety(&text.map(str::to_owned), None);
    }
    if distress {
        report.beacon = Some(match state {
            Some(ais::BeaconState::Active) => BeaconState::Active,
            Some(ais::BeaconState::Test) => BeaconState::Test,
            Some(ais::BeaconState::Off) => BeaconState::Off,
            Some(ais::BeaconState::Cancelled) => BeaconState::Cancelled,
            None => BeaconState::Unknown,
        });
    }
}

fn mobile_aid_motion(aid: &ais::SlotAidToNavigation) -> MotionReport {
    let (course, speed) = match aid.extent {
        AidExtent::Movement { course, speed } => (
            match course {
                AidCourse::Course(course) => Some(course),
                _ => None,
            },
            speed,
        ),
        _ => (None, None),
    };
    let moves = speed.is_some_and(|speed| speed > 2.0 * KNOT);
    MotionReport {
        motion: Motion {
            position: aid.position,
            course,
            speed,
            fix: fix(aid.time_stamp),
            ..Motion::new(if moves { SOMETIMES } else { SELDOM })
        },
        outdated: aid.status == ais::AidStatus::OffStationUnknown,
        second: second(aid.time_stamp),
        replaces: match aid.extent {
            AidExtent::PolygonCorner { .. } | AidExtent::Line { .. } => Replaces::Part,
            _ => Replaces::Always,
        },
    }
}

fn safety(text: &Option<String>, to: Option<u32>) -> Option<SafetyText> {
    let text = text.as_deref()?.into();
    Some(SafetyText { to, text })
}

/// The part of an extent that a type 28 carries. A raw one has no known meaning and is not kept.
fn extent(aid: &ais::SlotAidToNavigation) -> Option<ExtentReport> {
    let extent = match aid.extent {
        AidExtent::Structure { radius, height } => Extent::Structure { radius, height },
        AidExtent::SwingCircle { radius } => Extent::SwingCircle { radius },
        AidExtent::Movement { course, speed } => Extent::Movement {
            course: match course {
                AidCourse::Course(course) => Course::Course(course),
                AidCourse::Unreported => Course::Unreported,
                AidCourse::HeldOnStation => Course::HeldOnStation,
                AidCourse::Adrift => Course::Adrift,
                AidCourse::Tethered => Course::Tethered,
                AidCourse::Unknown => Course::Unknown,
            },
            speed,
        },
        AidExtent::PolygonCorner { number, lines } => Extent::PolygonCorner { number, lines },
        AidExtent::Circle { radius } => Extent::Circle { radius },
        AidExtent::Line {
            kind,
            bearing,
            length,
        } => Extent::Line {
            kind: match kind {
                AidLineKind::FromPosition => AidLine::FromPosition,
                AidLineKind::SectorSide => AidLine::SectorSide,
                AidLineKind::ThroughPosition => AidLine::ThroughPosition,
                AidLineKind::QuadrilateralSide => AidLine::QuadrilateralSide,
            },
            bearing,
            length,
        },
        AidExtent::Raw { .. } => return None,
    };
    Some(ExtentReport {
        extent,
        position: aid
            .position
            .filter(|_| aid.status != ais::AidStatus::OffStationUnknown),
        more: aid.more_extents,
    })
}

fn class_a_fresh_for(mmsi: u32, status: NavStatus, speed: Option<f64>) -> Duration {
    let lies = matches!(status, NavStatus::AtAnchor | NavStatus::Moored);
    if DistressBeacon::of(mmsi).is_some() {
        BEACON
    } else if lies && speed.is_none_or(|speed| speed <= 3.0 * KNOT) {
        SELDOM
    } else {
        OFTEN
    }
}

fn class_b_fresh_for(mmsi: u32, speed: Option<f64>, carrier_sense: bool) -> Duration {
    if DistressBeacon::of(mmsi).is_some() {
        return BEACON;
    }
    match speed {
        Some(speed) if speed > 14.0 * KNOT && !carrier_sense => OFTEN,
        Some(speed) if speed >= 2.0 * KNOT => SOMETIMES,
        _ => SELDOM,
    }
}

fn text(text: &Option<String>) -> Option<std::sync::Arc<str>> {
    text.as_deref().map(Into::into)
}

/// A ship type, where 0 stands for "not available".
fn known(ship_type: u8) -> Option<u8> {
    (ship_type != 0).then_some(ship_type)
}

/// The size, unless all four distances are 0, which stands for "not available".
fn size(d: Dimensions) -> Option<Size> {
    let given = [d.to_bow, d.to_stern, d.to_port, d.to_starboard]
        .iter()
        .any(|distance| *distance != 0);
    given.then_some(Size::Dimensions {
        to_bow: d.to_bow,
        to_stern: d.to_stern,
        to_port: d.to_port,
        to_starboard: d.to_starboard,
    })
}

fn turn_rate(rate: RateOfTurn) -> TurnRate {
    match rate {
        RateOfTurn::Rate(rate) => TurnRate::Rate(rate),
        RateOfTurn::RightBeyondRange => TurnRate::ToStarboard,
        RateOfTurn::LeftBeyondRange => TurnRate::ToPort,
    }
}

/// The report with the second its position was fixed at.
fn timed(report: MotionReport, time_stamp: TimeStamp) -> MotionReport {
    MotionReport {
        second: second(time_stamp),
        ..report
    }
}

fn second(time_stamp: TimeStamp) -> Option<u8> {
    match time_stamp {
        TimeStamp::Second(second) => Some(second),
        _ => None,
    }
}

fn fix(time_stamp: TimeStamp) -> Option<Fix> {
    match time_stamp {
        TimeStamp::Second(_) => Some(Fix::Live),
        TimeStamp::Manual => Some(Fix::Manual),
        TimeStamp::DeadReckoning => Some(Fix::DeadReckoning),
        TimeStamp::Inoperative => Some(Fix::Inoperative),
        TimeStamp::NotAvailable => None,
    }
}

fn status(status: NavStatus) -> Option<NavigationStatus> {
    Some(match status {
        NavStatus::UnderWayEngine => NavigationStatus::UnderWayEngine,
        NavStatus::AtAnchor => NavigationStatus::AtAnchor,
        NavStatus::NotUnderCommand => NavigationStatus::NotUnderCommand,
        NavStatus::RestrictedManoeuvrability => NavigationStatus::RestrictedManoeuvrability,
        NavStatus::ConstrainedByDraught => NavigationStatus::ConstrainedByDraught,
        NavStatus::Moored => NavigationStatus::Moored,
        NavStatus::Aground => NavigationStatus::Aground,
        NavStatus::Fishing => NavigationStatus::Fishing,
        NavStatus::UnderWaySailing => NavigationStatus::UnderWaySailing,
        NavStatus::TowingAstern => NavigationStatus::TowingAstern,
        NavStatus::PushingAhead => NavigationStatus::PushingAhead,
        NavStatus::AisSartActive => NavigationStatus::BeaconActive,
        NavStatus::ReservedHsc | NavStatus::ReservedWig | NavStatus::Reserved => {
            NavigationStatus::Reserved
        }
        NavStatus::Undefined => return None,
    })
}

fn aid_station(station: ais::AidStation) -> AidStation {
    match station {
        ais::AidStation::Floating => AidStation::Floating,
        ais::AidStation::Fixed => AidStation::Fixed,
        ais::AidStation::SyntheticPredicted => AidStation::SyntheticPredicted,
        ais::AidStation::SyntheticMonitored => AidStation::SyntheticMonitored,
        ais::AidStation::Virtual => AidStation::Virtual,
        ais::AidStation::Mobile => AidStation::Mobile,
        ais::AidStation::Reserved(raw) => AidStation::Reserved(raw),
    }
}

fn aid_status(status: ais::AidStatus) -> AidStatus {
    match status {
        ais::AidStatus::OnStation => AidStatus::OnStation,
        ais::AidStatus::NotProperlyVisible => AidStatus::NotProperlyVisible,
        ais::AidStatus::IntendedPosition => AidStatus::IntendedPosition,
        ais::AidStatus::OffStationUnknown => AidStatus::OffStationUnknown,
        ais::AidStatus::OffStation => AidStatus::OffStation,
        ais::AidStatus::Adrift => AidStatus::Adrift,
        ais::AidStatus::Removed => AidStatus::Removed,
        ais::AidStatus::Temporary => AidStatus::Temporary,
        ais::AidStatus::UnmarkedHazard => AidStatus::UnmarkedHazard,
        ais::AidStatus::UnmarkedObstruction => AidStatus::UnmarkedObstruction,
        ais::AidStatus::Reserved(raw) => AidStatus::Reserved(raw),
    }
}

#[cfg(test)]
mod tests;
