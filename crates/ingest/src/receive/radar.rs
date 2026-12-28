//! What a radar says of its targets (SPEC-0182). Pure.

use engine_api::{AngleReference, RadarReport, RadarStatus, RadarTrack, Referenced};
use geodesy::Angle;

use crate::n2k::typed::messages::{Message, decode};
use crate::nmea0183::parse::{TargetAngle, TargetReference, TargetStatus, Tlb, Tll, Ttm};

fn status(status: TargetStatus) -> RadarStatus {
    match status {
        TargetStatus::Lost => RadarStatus::Lost,
        TargetStatus::Acquiring => RadarStatus::Acquiring,
        TargetStatus::Tracking => RadarStatus::Tracking,
    }
}

fn referenced(angle: TargetAngle) -> Referenced {
    Referenced {
        angle: angle.angle,
        reference: match angle.reference {
            TargetReference::True => AngleReference::True,
            TargetReference::Relative => AngleReference::Relative,
        },
    }
}

pub(super) fn track(ttm: &Ttm) -> Option<RadarReport> {
    Some(RadarReport::Track {
        number: ttm.number?,
        name: ttm.name.clone(),
        status: ttm.status.map(status),
        track: RadarTrack {
            distance: ttm.distance,
            bearing: ttm.bearing.map(referenced),
            speed: ttm.speed,
            course: ttm.course.map(referenced),
            cpa: ttm.cpa,
            tcpa: ttm.time_to_cpa,
        },
    })
}

pub(super) fn position(tll: &Tll) -> Option<RadarReport> {
    Some(RadarReport::Position {
        number: tll.number?,
        name: tll.name.clone(),
        status: tll.status.map(status),
        position: tll.position,
    })
}

pub(super) fn names(tlb: &Tlb) -> Option<RadarReport> {
    let names: Vec<(u16, String)> = tlb
        .targets
        .iter()
        .filter_map(|t| Some((t.number?, t.label.clone()?)))
        .collect();
    (!names.is_empty()).then_some(RadarReport::Names(names))
}

/// What PGN 128520 says of a target.
pub(super) fn track_2000(payload: &[u8]) -> Option<RadarReport> {
    let Some(Message::TrackedTargetData(target)) = decode(128_520, payload) else {
        return None;
    };
    // The database's numbers: cancelled, acquiring, tracking, lost.
    let status = target.track_status.and_then(|s| match s.code {
        0 | 3 => Some(RadarStatus::Lost),
        1 => Some(RadarStatus::Acquiring),
        2 => Some(RadarStatus::Tracking),
        _ => None,
    });
    let reference = target.bearing_reference.and_then(|r| match r.code {
        0 => Some(AngleReference::True),
        1 => Some(AngleReference::Magnetic),
        _ => None,
    });
    let referenced = |angle: Option<f64>| {
        Some(Referenced {
            angle: Angle::from_radians(angle?),
            reference: reference?,
        })
    };
    Some(RadarReport::Track {
        number: u16::try_from(target.target_id?).ok()?,
        name: target.name.clone(),
        status,
        track: RadarTrack {
            distance: target.distance,
            bearing: referenced(target.bearing),
            speed: target.speed,
            course: referenced(target.course),
            cpa: target.cpa,
            tcpa: target.tcpa,
        },
    })
}
