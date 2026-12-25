//! Older navigation sentences: APA, BEC, XTR, ZFO, GTD, RMA and TRF (SPEC-0122). Their values are
//! read and fill nothing, so none of them can be shown as a live fix.

use super::*;

/// The values of a valid APA.
#[derive(Debug, Clone, PartialEq)]
pub struct ApaData {
    /// Cross-track error.
    pub cross_track: Option<CrossTrack>,
    /// Arrival circle entered.
    pub arrival_circle_entered: Option<bool>,
    /// Perpendicular at the waypoint passed.
    pub perpendicular_passed: Option<bool>,
    /// Bearing from the origin to the destination.
    pub bearing_origin_to_destination: Option<Bearing>,
    /// Destination waypoint.
    pub destination: Option<WaypointId>,
}

/// APA: autopilot sentence A.
#[derive(Debug, Clone, PartialEq)]
pub struct Apa {
    /// Who sent it.
    pub talker: Talker,
    /// Void (a status that is not `A`), or the values.
    pub status: Validity<ApaData>,
}

/// BEC: bearing and distance to a waypoint from a dead-reckoned position.
#[derive(Debug, Clone, PartialEq)]
pub struct Bec {
    /// Who sent it.
    pub talker: Talker,
    /// Void (the mode says the position is not live), or the values.
    pub status: Validity<WaypointBearingData>,
}

/// XTR: cross-track error from a dead-reckoned position.
#[derive(Debug, Clone, PartialEq)]
pub struct Xtr {
    /// Who sent it.
    pub talker: Talker,
    /// Cross-track error.
    pub cross_track: Option<CrossTrack>,
}

/// ZFO: UTC and time since the origin waypoint.
#[derive(Debug, Clone, PartialEq)]
pub struct Zfo {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time.
    pub time: Option<UtcTime>,
    /// Time elapsed, seconds.
    pub elapsed: Option<f64>,
    /// Origin waypoint.
    pub origin: Option<WaypointId>,
}

/// GTD: a position as Loran-C time differences.
#[derive(Debug, Clone, PartialEq)]
pub struct Gtd {
    /// Who sent it.
    pub talker: Talker,
    /// The five time differences, seconds.
    pub time_differences: [Option<f64>; 5],
}

/// The values of a valid RMA.
#[derive(Debug, Clone, PartialEq)]
pub struct RmaData {
    /// Position.
    pub position: Option<Position>,
    /// Time difference A, seconds.
    pub time_difference_a: Option<f64>,
    /// Time difference B, seconds.
    pub time_difference_b: Option<f64>,
    /// Speed over ground, metres per second.
    pub speed_over_ground: Option<f64>,
    /// Course over ground, true.
    pub course_over_ground: Option<Angle>,
    /// Magnetic variation, east positive.
    pub magnetic_variation: Option<Angle>,
    /// Positioning mode; absent when the sentence has none.
    pub mode: Option<PositionMode>,
}

/// RMA: recommended minimum data from a Loran-C receiver.
#[derive(Debug, Clone, PartialEq)]
pub struct Rma {
    /// Who sent it.
    pub talker: Talker,
    /// Void (a status that is not `A`, or a mode that is not live), or the values.
    pub status: Validity<RmaData>,
}

/// The values of a valid TRF.
#[derive(Debug, Clone, PartialEq)]
pub struct TrfData {
    /// UTC time of the fix.
    pub time: Option<UtcTime>,
    /// Date of the fix.
    pub date: Option<Date>,
    /// Position.
    pub position: Option<Position>,
    /// Satellite elevation.
    pub elevation: Option<Angle>,
    /// Iterations.
    pub iterations: Option<u32>,
    /// Doppler intervals.
    pub doppler_intervals: Option<u32>,
    /// Update distance, metres.
    pub update_distance: Option<f64>,
    /// Satellite number.
    pub satellite: Option<u32>,
}

/// TRF: a TRANSIT satellite fix.
#[derive(Debug, Clone, PartialEq)]
pub struct Trf {
    /// Who sent it.
    pub talker: Talker,
    /// Void (a last field that is not `A`), or the values.
    pub status: Validity<TrfData>,
}

pub(super) fn decode_apa(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if !statuses_allow(at(f, 0), at(f, 1)) {
        return Ok(Sentence::Apa(Apa {
            talker,
            status: Validity::Void,
        }));
    }
    let magnitude = at(f, 2);
    // `K` is kilometres here; everything else goes by the nautical-mile rule.
    let cross_track = if at(f, 4) == "K" {
        cross_track(magnitude, at(f, 3), Some("N"))?.map(|xte| CrossTrack {
            distance: xte.distance / NAUTICAL_MILE * 1000.0,
            ..xte
        })
    } else {
        cross_track(magnitude, at(f, 3), Some(at(f, 4)))?
    };
    Ok(Sentence::Apa(Apa {
        talker,
        status: Validity::Valid(ApaData {
            cross_track,
            arrival_circle_entered: arrival_flag(at(f, 5))?,
            perpendicular_passed: arrival_flag(at(f, 6))?,
            bearing_origin_to_destination: bearing(at(f, 7), at(f, 8))?,
            destination: waypoint_id(at(f, 9))?,
        }),
    }))
}

pub(super) fn decode_bec(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Bec(Bec {
        talker,
        status: waypoint_bearing(f)?,
    }))
}

pub(super) fn decode_xtr(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Xtr(Xtr {
        talker,
        cross_track: cross_track(at(f, 0), at(f, 1), Some(at(f, 2)))?,
    }))
}

pub(super) fn decode_zfo(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Zfo(Zfo {
        talker,
        time: time(at(f, 0))?,
        elapsed: duration(at(f, 1))?,
        origin: waypoint_id(at(f, 2))?,
    }))
}

/// A time difference in microseconds, as seconds.
fn time_difference(text: &str) -> Result<Option<f64>, ParseError> {
    Ok(non_negative(text, Field::TimeDifference)?.map(|microseconds| microseconds / 1e6))
}

pub(super) fn decode_gtd(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let mut time_differences = [None; 5];
    for (index, slot) in time_differences.iter_mut().enumerate() {
        *slot = time_difference(at(f, index))?;
    }
    Ok(Sentence::Gtd(Gtd {
        talker,
        time_differences,
    }))
}

pub(super) fn decode_rma(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let Some(mode) = optional_mode(at(f, 11)).filter(|_| at(f, 0) == "A") else {
        return Ok(Sentence::Rma(Rma {
            talker,
            status: Validity::Void,
        }));
    };
    Ok(Sentence::Rma(Rma {
        talker,
        status: Validity::Valid(RmaData {
            position: position(at(f, 1), at(f, 2), at(f, 3), at(f, 4))?,
            time_difference_a: time_difference(at(f, 5))?,
            time_difference_b: time_difference(at(f, 6))?,
            speed_over_ground: non_negative(at(f, 7), Field::Speed)?.map(|knots| knots * KNOT),
            course_over_ground: angle(at(f, 8), Field::Course)?,
            magnetic_variation: variation(at(f, 9), at(f, 10))?,
            mode,
        }),
    }))
}

pub(super) fn decode_trf(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if at(f, 11) != "A" {
        // As for a void RMC, nothing else is read.
        time(at(f, 0))?;
        date(at(f, 1))?;
        return Ok(Sentence::Trf(Trf {
            talker,
            status: Validity::Void,
        }));
    }
    Ok(Sentence::Trf(Trf {
        talker,
        status: Validity::Valid(TrfData {
            time: time(at(f, 0))?,
            date: date(at(f, 1))?,
            position: position(at(f, 2), at(f, 3), at(f, 4), at(f, 5))?,
            elevation: up_to(at(f, 6), Field::Elevation, 90.0)?.map(Angle::from_degrees),
            iterations: whole(at(f, 7), Field::Count, 0, u32::MAX)?,
            doppler_intervals: whole(at(f, 8), Field::Count, 0, u32::MAX)?,
            update_distance: non_negative(at(f, 9), Field::Distance)?
                .map(|miles| miles * NAUTICAL_MILE),
            satellite: whole(at(f, 10), Field::Satellite, 0, u32::MAX)?,
        }),
    }))
}
