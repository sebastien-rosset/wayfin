//! Which field of which NMEA 0183 sentence fills which path of the store (SPEC-0031, SPEC-0068).
//!
//! The mapping is the table [`ROWS`]: one row per sentence field. [`entries`] runs the rows of a
//! sentence and says what the store is told; [`store_config`] turns the same rows into the timeouts
//! and priorities of the store. Values are SI already (the decoders convert) and nothing here reads a
//! clock: the caller applies the entries at the time it received the line.

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use engine_api::{Key, SourceId, Value};
use geodesy::{Angle, Position};
use navcore::store::Config;
use navcore::store::PathConfig;
use navcore::store::Report;
use navcore::store::SourcePattern;
use navcore::variation;
use navcore::wind;

pub mod ais;
pub mod assigned;
pub mod course;
pub mod dsc;
pub mod fix;
pub mod n2k;
pub(crate) mod statement;

use crate::nmea0183::parse::{
    Date, FixQuality, GsaFix, Hdg, HeadingMode, NavigationStatus, PositionMode, RpmSource,
    Sentence, UtcTime, Validity, WindReference, Xdr,
};
use crate::nmea0183::transducer::{Measurement, Quantity, Role, measure};

/// The connection a sentence came from, by the name the settings give it (`gps1`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Origin {
    name: Arc<str>,
    /// Which further sender of the connection this is, as it is written in a source's name
    /// (SPEC-0115); `None` for the sender that has the plain name.
    sender: Option<Arc<str>>,
    /// How preferred the connection is: a lower one comes first, and equal ones are alike.
    tier: u32,
}

impl Origin {
    /// An origin from the connection's name.
    pub fn new(name: &str) -> Self {
        Self {
            name: Arc::from(name),
            sender: None,
            tier: 0,
        }
    }

    /// The same connection with this preference, a lower one coming first (SPEC-0169). It decides
    /// before the rank of a message and the protocol; connections of one tier are alike in it.
    #[must_use]
    pub fn with_tier(mut self, tier: u32) -> Self {
        self.tier = tier;
        self
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.name
    }

    /// The same connection, for a further sender at `address`. The characters that end a part of a
    /// source's name are written as `-`.
    #[must_use]
    pub fn from_sender(&self, address: IpAddr) -> Self {
        let tag: String = address
            .to_string()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        Self {
            name: Arc::clone(&self.name),
            sender: Some(tag.into()),
            tier: self.tier,
        }
    }

    /// What the names of this sender's sources have before their last part: nothing, or `tag/`.
    fn sender_part(&self) -> String {
        self.sender
            .as_ref()
            .map_or_else(String::new, |sender| format!("{sender}/"))
    }
}

/// One thing the store is told: whose value, who says so, and what.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The own vessel and a path of the table.
    pub key: Key,
    /// `nmea0183:<connection>:<talker><type>`.
    pub source: SourceId,
    /// A value, or "alive, no valid data".
    pub report: Report,
}

/// What a row finds in a sentence.
#[derive(Debug, Clone, PartialEq)]
enum Read {
    /// The field is empty, or the sentence does not speak of this path: nothing to say.
    Absent,
    /// The sentence is void, or its mode says the value is not a live one.
    NotLive,
    /// A live value.
    Value(Value),
}

/// One row of the table: a field of a sentence type and the path it fills.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    /// The three-letter sentence type.
    pub sentence: &'static str,
    /// The field, in words.
    pub field: &'static str,
    /// The Signal K path.
    pub path: &'static str,
    /// How long a value of this path stays fresh.
    pub timeout: Duration,
    /// The place of this sentence among those that fill the path; 1 is preferred.
    pub rank: u8,
    read: fn(&Sentence) -> Read,
}

const fn row(
    sentence: &'static str,
    field: &'static str,
    path: &'static str,
    timeout_seconds: u64,
    rank: u8,
    read: fn(&Sentence) -> Read,
) -> Row {
    Row {
        sentence,
        field,
        path,
        timeout: Duration::from_secs(timeout_seconds),
        rank,
        read,
    }
}

/// How a row reads its sentence: `plain` for a type without a status, `valid` for one that can be
/// void, which is decided here once and not in each row.
macro_rules! read {
    (mwv $reference:expr, |$d:ident| $value:expr) => {
        |sentence| match sentence {
            Sentence::Mwv(s) => match &s.status {
                Validity::Valid($d) if $d.reference == Some($reference) => $value,
                Validity::Valid(_) => Read::Absent,
                // A void sentence speaks only of the wind it names, and of both if it names none.
                Validity::Void if s.void_reference.is_some_and(|r| r != $reference) => Read::Absent,
                Validity::Void => Read::NotLive,
            },
            _ => Read::Absent,
        }
    };
    (plain $kind:ident, |$d:ident| $value:expr) => {
        |sentence| match sentence {
            Sentence::$kind($d) => $value,
            _ => Read::Absent,
        }
    };
    (valid $kind:ident, |$d:ident| $value:expr) => {
        |sentence| match sentence {
            Sentence::$kind(s) => match &s.status {
                Validity::Valid($d) => $value,
                Validity::Void => Read::NotLive,
            },
            _ => Read::Absent,
        }
    };
}

/// The table of SPEC-0031 and SPEC-0068: a line per field, in the order of the spec.
#[rustfmt::skip]
pub const ROWS: &[Row] = &[
    // Position and motion over the ground.
    row("GGA", "position", "navigation.position", 5, 1, read!(plain Gga, |d| if_live(gga_live(d.quality), position(d.position)))),
    row("GNS", "position", "navigation.position", 5, 2, read!(valid Gns, |d| if_live(gns_live(&d.modes), position(d.position)))),
    row("RMC", "position", "navigation.position", 5, 3, read!(valid Rmc, |d| position(d.position))),
    row("GLL", "position", "navigation.position", 5, 4, read!(valid Gll, |d| if_live(d.mode.is_none_or(live), position(d.position)))),
    row("RMC", "speed over ground", "navigation.speedOverGround", 5, 1, read!(valid Rmc, |d| number(d.speed_over_ground))),
    row("VTG", "speed over ground", "navigation.speedOverGround", 5, 2, read!(valid Vtg, |d| number(d.speed_over_ground))),
    row("RMC", "course over ground", "navigation.courseOverGroundTrue", 5, 1, read!(valid Rmc, |d| angle(d.course_over_ground))),
    row("VTG", "true course", "navigation.courseOverGroundTrue", 5, 2, read!(valid Vtg, |d| angle(d.course_true))),
    row("VTG", "magnetic course", "navigation.courseOverGroundMagnetic", 5, 1, read!(valid Vtg, |d| angle(d.course_magnetic))),
    row("RMC", "magnetic variation", "navigation.magneticVariation", 5, 1, read!(valid Rmc, |d| angle(d.magnetic_variation))),
    row("HDG", "variation", "navigation.magneticVariation", 5, 2, read!(plain Hdg, |d| angle(d.variation))),
    // GNSS quality.
    row("GGA", "satellites", "navigation.gnss.satellites", 10, 1, read!(plain Gga, |d| number(d.satellites))),
    row("GNS", "satellites", "navigation.gnss.satellites", 10, 2, read!(valid Gns, |d| number(d.satellites))),
    row("GGA", "HDOP", "navigation.gnss.horizontalDilution", 10, 1, read!(plain Gga, |d| number(d.hdop))),
    row("GNS", "HDOP", "navigation.gnss.horizontalDilution", 10, 2, read!(valid Gns, |d| number(d.hdop))),
    row("GSA", "HDOP", "navigation.gnss.horizontalDilution", 10, 3, read!(plain Gsa, |d| if_live(matches!(d.fix, Some(GsaFix::Fix2d | GsaFix::Fix3d)), number(d.hdop)))),
    row("GSA", "PDOP", "navigation.gnss.positionDilution", 10, 1, read!(plain Gsa, |d| if_live(matches!(d.fix, Some(GsaFix::Fix2d | GsaFix::Fix3d)), number(d.pdop)))),
    row("GSA", "VDOP", "navigation.gnss.verticalDilution", 10, 1, read!(plain Gsa, |d| if_live(matches!(d.fix, Some(GsaFix::Fix2d | GsaFix::Fix3d)), number(d.vdop)))),
    row("GSA", "fix mode", "navigation.gnss.fixDimension", 10, 1, read!(plain Gsa, |d| gsa_dimension(d.fix))),
    row("GGA", "altitude", "navigation.gnss.antennaAltitude", 10, 1, read!(plain Gga, |d| if_live(gga_live(d.quality), number(d.altitude)))),
    row("GNS", "altitude", "navigation.gnss.antennaAltitude", 10, 2, read!(valid Gns, |d| if_live(gns_live(&d.modes), number(d.altitude)))),
    row("GGA", "geoid separation", "navigation.gnss.geoidalSeparation", 10, 1, read!(plain Gga, |d| number(d.geoid_separation))),
    row("GNS", "geoid separation", "navigation.gnss.geoidalSeparation", 10, 2, read!(valid Gns, |d| number(d.geoid_separation))),
    row("GNS", "differential age", "navigation.gnss.differentialAge", 10, 1, read!(valid Gns, |d| number(d.differential_age))),
    row("GNS", "differential station", "navigation.gnss.differentialReference", 10, 1, read!(valid Gns, |d| station(d.differential_station, d.differential_age))),
    row("GGA", "differential age", "navigation.gnss.differentialAge", 10, 2, read!(plain Gga, |d| number(d.differential_age))),
    row("GGA", "differential station", "navigation.gnss.differentialReference", 10, 2, read!(plain Gga, |d| station(d.differential_station, d.differential_age))),
    // The receiver's own estimate of its horizontal error (SPEC-0181).
    row("GST", "position error", "navigation.gnss.positionError", 10, 1, read!(plain Gst, |d| number(d.latitude_deviation.zip(d.longitude_deviation).map(|(north, east)| north.hypot(east))))),
    row("GRME", "position error", "navigation.gnss.positionError", 10, 2, read!(plain Pgrme, |d| number(d.horizontal))),
    // How the fix was made and whether the receiver trusts it (SPEC-0053).
    row("GGA", "fix quality", "navigation.gnss.methodQuality", 5, 1, read!(plain Gga, |d| gga_method(d.quality))),
    row("GNS", "modes", "navigation.gnss.methodQuality", 5, 2, read!(valid Gns, |d| gns_method(&d.modes))),
    row("RMC", "mode", "navigation.gnss.methodQuality", 5, 3, read!(valid Rmc, |d| mode_method(d.mode))),
    row("GLL", "mode", "navigation.gnss.methodQuality", 5, 4, read!(valid Gll, |d| mode_method(d.mode))),
    row("GNS", "navigational status", "navigation.gnss.integrity", 5, 1, read!(valid Gns, |d| integrity(d.navigation_status))),
    row("RMC", "navigational status", "navigation.gnss.integrity", 5, 2, read!(valid Rmc, |d| integrity(d.navigation_status))),
    // Date and time (SPEC-0068, as the other rows below that name it).
    row("RMC", "date and time", "navigation.datetime", 5, 1, rmc_time),
    row("ZDA", "date and time", "navigation.datetime", 5, 2, read!(plain Zda, |d| time(d.date, d.time))),
    // Heading, turn and rudder.
    row("THS", "true heading", "navigation.headingTrue", 2, 1, read!(valid Ths, |d| if_live(d.mode == HeadingMode::Autonomous, angle(d.heading)))),
    row("HDT", "heading", "navigation.headingTrue", 2, 2, read!(plain Hdt, |d| angle(d.heading))),
    row("VHW", "true heading", "navigation.headingTrue", 2, 3, read!(plain Vhw, |d| angle(d.heading_true))),
    row("HDM", "heading", "navigation.headingMagnetic", 2, 1, read!(plain Hdm, |d| angle(d.heading))),
    row("HDG", "heading", "navigation.headingMagnetic", 2, 2, read!(plain Hdg, |d| compass(d))),
    row("VHW", "magnetic heading", "navigation.headingMagnetic", 2, 3, read!(plain Vhw, |d| angle(d.heading_magnetic))),
    row("HDG", "deviation", "navigation.magneticDeviation", 2, 1, read!(plain Hdg, |d| angle(d.deviation))),
    row("ROT", "rate of turn", "navigation.rateOfTurn", 2, 1, read!(valid Rot, |d| number(d.rate_of_turn))),
    row("RSA", "starboard rudder", "steering.rudderAngle", 2, 1, read!(plain Rsa, |d| if_live(!d.starboard_void, angle(d.starboard)))),
    // Speed through the water and the log.
    row("VHW", "speed through water", "navigation.speedThroughWater", 2, 1, read!(plain Vhw, |d| number(d.speed_through_water))),
    // The two-axis log (SPEC-0182). One ground component alone is not the speed over ground.
    row("VBW", "water speed along the hull", "navigation.speedThroughWater", 2, 2, read!(plain Vbw, |d| number(d.water_longitudinal))),
    row("VBW", "water speed across the hull", "navigation.speedThroughWaterTransverse", 2, 1, read!(plain Vbw, |d| number(d.water_transverse))),
    row("VBW", "ground speed", "navigation.speedOverGround", 5, 3, read!(plain Vbw, |d| number(d.ground_longitudinal.zip(d.ground_transverse).map(|(ahead, across)| ahead.hypot(across))))),
    // Sentences of one maker (SPEC-0183). PHTRO and PSXN say roll positive port up, and PSXN heave
    // positive down: both are turned here.
    row("HTRO", "pitch", "navigation.attitude.pitch", 2, 2, read!(plain Phtro, |d| angle(d.pitch))),
    row("HTRO", "roll", "navigation.attitude.roll", 2, 2, read!(plain Phtro, |d| number(d.roll.map(|roll| -roll.radians())))),
    row("SXN,23", "pitch", "navigation.attitude.pitch", 2, 3, read!(plain Psxn23, |d| angle(d.pitch))),
    row("SXN,23", "roll", "navigation.attitude.roll", 2, 3, read!(plain Psxn23, |d| number(d.roll.map(|roll| -roll.radians())))),
    row("SXN,23", "heave", "environment.heave", 2, 1, read!(plain Psxn23, |d| number(d.heave.map(|down| -down)))),
    row("SXN,23", "true heading", "navigation.headingTrue", 2, 4, read!(plain Psxn23, |d| angle(d.heading))),
    row("RDID", "true heading", "navigation.headingTrue", 2, 5, read!(plain Prdid, |d| angle(d.heading))),
    row("FEC,GPatt", "heading", "navigation.headingTrue", 2, 6, read!(plain Pfecatt, |d| angle(d.heading))),
    row("SKPDPT", "depth", "environment.depth.belowTransducer", 5, 3, read!(plain Pskpdpt, |d| number(d.depth))),
    row("SKPDPT", "depth and offset to the surface", "environment.depth.belowSurface", 5, 3, read!(plain Pskpdpt, |d| number(d.depth.zip(to_surface(d.offset)).map(|(depth, offset)| depth + offset)))),
    row("SKPDPT", "depth and offset to the keel", "environment.depth.belowKeel", 5, 3, read!(plain Pskpdpt, |d| number(d.depth.zip(to_keel(d.offset)).map(|(depth, offset)| depth - offset)))),
    row("SKPDPT", "offset to the surface", "environment.depth.surfaceToTransducer", 5, 2, read!(plain Pskpdpt, |d| number(to_surface(d.offset)))),
    row("SKPDPT", "offset to the keel", "environment.depth.transducerToKeel", 5, 2, read!(plain Pskpdpt, |d| number(to_keel(d.offset)))),
    // SeaTalk datagrams (SPEC-0215), after every native sentence.
    row("ALK", "depth", "environment.depth.belowTransducer", 5, 4, read!(plain SeaTalk, |d| if_live(!d.depth_void, number(d.depth)))),
    row("ALK", "wind angle", "environment.wind.angleApparent", 2, 3, read!(plain SeaTalk, |d| number(d.wind_angle))),
    row("ALK", "wind speed", "environment.wind.speedApparent", 2, 3, read!(plain SeaTalk, |d| number(d.wind_speed))),
    row("ALK", "speed through water", "navigation.speedThroughWater", 2, 3, read!(plain SeaTalk, |d| number(d.speed_through_water))),
    row("ALK", "total", "navigation.log", 30, 2, read!(plain SeaTalk, |d| number(d.log))),
    row("ALK", "trip", "navigation.trip.log", 30, 2, read!(plain SeaTalk, |d| number(d.trip))),
    row("ALK", "water temperature", "environment.water.temperature", 60, 4, read!(plain SeaTalk, |d| number(d.water_temperature))),
    row("ALK", "speed over ground", "navigation.speedOverGround", 5, 4, read!(plain SeaTalk, |d| number(d.speed_over_ground))),
    row("ALK", "course over ground", "navigation.courseOverGroundMagnetic", 5, 2, read!(plain SeaTalk, |d| number(d.course_magnetic))),
    row("ALK", "heading", "navigation.headingMagnetic", 2, 4, read!(plain SeaTalk, |d| number(d.heading_magnetic))),
    row("ALK", "rudder", "steering.rudderAngle", 2, 2, read!(plain SeaTalk, |d| number(d.rudder))),
    row("ALK", "variation", "navigation.magneticVariation", 5, 3, read!(plain SeaTalk, |d| number(d.variation))),
    row("NKEP,01", "target speed", "performance.targetSpeed", 5, 1, read!(plain Pnkep01, |d| number(d.target_speed))),
    row("NKEP,02", "course on the next tack", "performance.tackMagnetic", 5, 1, read!(plain Pnkep02, |d| angle(d.next_tack_course))),
    row("NKEP,03", "optimum angle", "performance.targetAngle", 5, 1, read!(plain Pnkep03, |d| number(d.optimum_angle.map(to_either_side)))),
    row("VPW", "speed parallel to the wind", "performance.velocityMadeGood", 5, 1, read!(plain Vpw, |d| number(d.speed))),
    row("VLW", "total (water)", "navigation.log", 30, 1, read!(plain Vlw, |d| number(d.water_total))),
    row("VLW", "since reset (water)", "navigation.trip.log", 30, 1, read!(plain Vlw, |d| number(d.water_since_reset))),
    // Depth.
    row("DPT", "depth", "environment.depth.belowTransducer", 5, 1, read!(plain Dpt, |d| number(d.depth))),
    row("DBT", "depth", "environment.depth.belowTransducer", 5, 2, read!(plain Dbt, |d| number(d.depth))),
    row("DBK", "depth", "environment.depth.belowKeel", 5, 1, read!(plain Dbk, |d| number(d.depth))),
    row("DBS", "depth", "environment.depth.belowSurface", 5, 1, read!(plain Dbs, |d| number(d.depth))),
    // SPEC-0068.
    row("DPT", "depth and offset to the surface", "environment.depth.belowSurface", 5, 2, read!(plain Dpt, |d| number(d.depth.zip(to_surface(d.offset)).map(|(depth, offset)| depth + offset)))),
    row("DPT", "depth and offset to the keel", "environment.depth.belowKeel", 5, 2, read!(plain Dpt, |d| number(d.depth.zip(to_keel(d.offset)).map(|(depth, offset)| depth - offset)))),
    row("DPT", "offset to the surface", "environment.depth.surfaceToTransducer", 5, 1, read!(plain Dpt, |d| number(to_surface(d.offset)))),
    row("DPT", "offset to the keel", "environment.depth.transducerToKeel", 5, 1, read!(plain Dpt, |d| number(to_keel(d.offset)))),
    // Current (SPEC-0068).
    row("VDR", "set (true)", "environment.current.setTrue", 5, 1, read!(plain Vdr, |d| angle(d.set_true))),
    row("VDR", "set (magnetic)", "environment.current.setMagnetic", 5, 1, read!(plain Vdr, |d| angle(d.set_magnetic))),
    row("VDR", "drift", "environment.current.drift", 5, 1, read!(plain Vdr, |d| number(d.drift))),
    // Transducers (SPEC-0068).
    row("XDR", "roll", "navigation.attitude.roll", 2, 1, read!(plain Xdr, |d| transducer(d, |m| m.role == Some(Role::Roll)))),
    row("XDR", "pitch", "navigation.attitude.pitch", 2, 1, read!(plain Xdr, |d| transducer(d, |m| m.role == Some(Role::Pitch)))),
    row("XDR", "air temperature", "environment.outside.temperature", 60, 3, read!(plain Xdr, |d| transducer(d, |m| m.role == Some(Role::AirTemperature)))),
    row("XDR", "water temperature", "environment.water.temperature", 60, 3, read!(plain Xdr, |d| transducer(d, |m| m.role == Some(Role::WaterTemperature)))),
    row("XDR", "barometric pressure", "environment.outside.pressure", 60, 2, read!(plain Xdr, |d| transducer(d, |m| m.role == Some(Role::BarometricPressure)))),
    // Nothing else on a boat is salt water, so it needs no name.
    row("XDR", "salinity", "environment.water.salinity", 60, 1, read!(plain Xdr, |d| transducer(d, |m| m.quantity == Quantity::Salinity))),
    // Engines and shafts, by the sender's number (SPEC-0068).
    row("RPM", "engine 0", "propulsion.engine0.revolutions", 5, 1, engine::<0>),
    row("RPM", "engine 1", "propulsion.engine1.revolutions", 5, 1, engine::<1>),
    row("RPM", "engine 2", "propulsion.engine2.revolutions", 5, 1, engine::<2>),
    row("RPM", "engine 3", "propulsion.engine3.revolutions", 5, 1, engine::<3>),
    row("RPM", "engine 4", "propulsion.engine4.revolutions", 5, 1, engine::<4>),
    row("RPM", "shaft 0", "propulsion.shaft0.revolutions", 5, 1, shaft::<0>),
    row("RPM", "shaft 1", "propulsion.shaft1.revolutions", 5, 1, shaft::<1>),
    row("RPM", "shaft 2", "propulsion.shaft2.revolutions", 5, 1, shaft::<2>),
    row("RPM", "shaft 3", "propulsion.shaft3.revolutions", 5, 1, shaft::<3>),
    row("RPM", "shaft 4", "propulsion.shaft4.revolutions", 5, 1, shaft::<4>),
    // Wind.
    row("MWV", "angle", "environment.wind.angleApparent", 2, 1, read!(mwv WindReference::Relative, |d| wind_angle(d.angle))),
    row("VWR", "angle", "environment.wind.angleApparent", 2, 2, read!(plain Vwr, |d| angle(d.angle))),
    row("MWV", "speed", "environment.wind.speedApparent", 2, 1, read!(mwv WindReference::Relative, |d| number(d.speed))),
    row("VWR", "speed", "environment.wind.speedApparent", 2, 2, read!(plain Vwr, |d| number(d.speed))),
    row("MWV", "angle", "environment.wind.angleTrueWater", 2, 1, read!(mwv WindReference::Theoretical, |d| wind_angle(d.angle))),
    row("VWT", "angle", "environment.wind.angleTrueWater", 2, 2, read!(plain Vwt, |d| angle(d.angle))),
    row("MWV", "speed", "environment.wind.speedTrue", 2, 1, read!(mwv WindReference::Theoretical, |d| number(d.speed))),
    row("VWT", "speed", "environment.wind.speedTrue", 2, 2, read!(plain Vwt, |d| number(d.speed))),
    row("MWD", "direction (true)", "environment.wind.directionTrue", 2, 1, read!(plain Mwd, |d| angle(d.direction_true))),
    row("MDA", "direction (true)", "environment.wind.directionTrue", 2, 2, read!(plain Mda, |d| angle(d.wind_direction_true))),
    row("MWD", "direction (magnetic)", "environment.wind.directionMagnetic", 2, 1, read!(plain Mwd, |d| angle(d.direction_magnetic))),
    row("MDA", "direction (magnetic)", "environment.wind.directionMagnetic", 2, 2, read!(plain Mda, |d| angle(d.wind_direction_magnetic))),
    row("MWD", "speed", "environment.wind.speedOverGround", 2, 1, read!(plain Mwd, |d| number(d.speed))),
    row("MDA", "speed", "environment.wind.speedOverGround", 2, 2, read!(plain Mda, |d| number(d.wind_speed))),
    // Water, air and pressure.
    row("MTW", "temperature", "environment.water.temperature", 60, 1, read!(plain Mtw, |d| number(d.temperature))),
    row("MDA", "water temperature", "environment.water.temperature", 60, 2, read!(plain Mda, |d| number(d.water_temperature))),
    row("MTA", "temperature", "environment.outside.temperature", 60, 1, read!(plain Mta, |d| number(d.temperature))),
    row("MDA", "air temperature", "environment.outside.temperature", 60, 2, read!(plain Mda, |d| number(d.air_temperature))),
    row("MDA", "pressure", "environment.outside.pressure", 60, 1, read!(plain Mda, |d| number(d.pressure))),
    row("MDA", "relative humidity", "environment.outside.relativeHumidity", 60, 1, read!(plain Mda, |d| number(d.relative_humidity))),
    row("MDA", "dew point", "environment.outside.dewPointTemperature", 60, 1, read!(plain Mda, |d| number(d.dew_point))),
];

/// The paths that say something about one fix, and so follow `navigation.position`: their values come
/// from the connection that the position comes from (SPEC-0063).
const FOLLOW_THE_POSITION: [&str; 12] = [
    "navigation.gnss.methodQuality",
    "navigation.gnss.integrity",
    "navigation.gnss.satellites",
    "navigation.gnss.horizontalDilution",
    "navigation.gnss.positionDilution",
    "navigation.gnss.antennaAltitude",
    "navigation.gnss.geoidalSeparation",
    "navigation.gnss.differentialAge",
    "navigation.gnss.differentialReference",
    "navigation.gnss.verticalDilution",
    "navigation.gnss.fixDimension",
    "navigation.gnss.positionError",
];

// --- What the rows are made of --------------------------------------------------------------------

fn number(value: Option<impl Into<f64>>) -> Read {
    value.map_or(Read::Absent, |v| Read::Value(Value::Number(v.into())))
}

/// A differential station, which is one only while corrections arrive: many receivers send `0000` with
/// no age.
fn station(station: Option<u16>, age: Option<f64>) -> Read {
    number(age.and(station))
}

/// Whether the fix of a GSA has two or three dimensions; without a fix it has neither.
fn gsa_dimension(fix: Option<GsaFix>) -> Read {
    match fix {
        Some(GsaFix::Fix2d) => code("2D"),
        Some(GsaFix::Fix3d) => code("3D"),
        Some(GsaFix::NoFix) | None => Read::NotLive,
    }
}

/// Days since 1970-01-01.
fn days(date: Date) -> i64 {
    // The proleptic Gregorian calendar in years that start in March, so that a leap day is the last.
    let shifted = (i64::from(date.month) + 9) % 12;
    let year = i64::from(date.year) - i64::from(date.month <= 2);
    let day_of_year = (153 * shifted + 2) / 5 + i64::from(date.day) - 1;
    365 * year + year / 4 - year / 100 + year / 400 + day_of_year - 719_468
}

/// Milliseconds since 1970, without what is less than one.
fn time(date: Option<Date>, time: Option<UtcTime>) -> Read {
    let (Some(date), Some(time)) = (date, time) else {
        return Read::Absent;
    };
    let days = days(date);
    let minutes = (days * 24 + i64::from(time.hour)) * 60 + i64::from(time.minute);
    // 0.29 s is a little less than 290 ms in binary.
    let milliseconds = (time.second * 1000.0 + 1e-6).floor();
    #[allow(clippy::cast_possible_truncation)] // 0 to 59 999.
    Read::Value(Value::Time(minutes * 60_000 + milliseconds as i64))
}

fn rmc_time(sentence: &Sentence) -> Read {
    match sentence {
        Sentence::Rmc(s) => match s.status {
            Validity::Valid(_) => time(s.date, s.time),
            Validity::Void => Read::NotLive,
        },
        _ => Read::Absent,
    }
}

/// The offset below a transducer (DPT, PSKPDPT) when it is to the surface: positive.
fn to_surface(offset: Option<f64>) -> Option<f64> {
    offset.filter(|offset| *offset > 0.0)
}

/// The offset below a transducer (DPT, PSKPDPT) when it is to the keel, without its sign.
fn to_keel(offset: Option<f64>) -> Option<f64> {
    offset.filter(|offset| *offset < 0.0).map(f64::abs)
}

/// An angle off the bow in -π to π: above 180° is to port.
fn to_either_side(angle: Angle) -> f64 {
    let radians = angle.radians();
    if radians > PI { radians - TAU } else { radians }
}

/// The first group of an XDR that measures what is wanted.
fn transducer(xdr: &Xdr, wanted: fn(&Measurement) -> bool) -> Read {
    let mut measured = xdr.groups.iter().filter_map(measure);
    number(measured.find(wanted).map(|m| m.value))
}

fn engine<const NUMBER: u8>(sentence: &Sentence) -> Read {
    revolutions(sentence, (RpmSource::Engine, NUMBER))
}

fn shaft<const NUMBER: u8>(sentence: &Sentence) -> Read {
    revolutions(sentence, (RpmSource::Shaft, NUMBER))
}

/// The revolutions of an RPM that is about this engine or shaft; a void one speaks of it too.
fn revolutions(sentence: &Sentence, wanted: (RpmSource, u8)) -> Read {
    let Sentence::Rpm(rpm) = sentence else {
        return Read::Absent;
    };
    match &rpm.status {
        Validity::Valid(d) if d.source.zip(d.number) == Some(wanted) => number(d.speed),
        Validity::Void if rpm.void_source == Some(wanted) => Read::NotLive,
        _ => Read::Absent,
    }
}

fn code(word: &'static str) -> Read {
    Read::Value(Value::Code(word.into()))
}

/// The word for a GGA's fix quality. It says what the receiver says, so it is a value also when the
/// position is not live.
fn gga_method(quality: Option<FixQuality>) -> Read {
    let Some(quality) = quality else {
        return Read::Absent;
    };
    match quality {
        FixQuality::NoFix => code("no GPS"),
        FixQuality::Gps => code("GNSS Fix"),
        FixQuality::Differential => code("DGNSS fix"),
        // 3 is a PPS fix, which the decoder keeps as a number.
        FixQuality::Other(3) => code("Precise GNSS"),
        FixQuality::RtkFixed => code("RTK fixed integer"),
        FixQuality::RtkFloat => code("RTK float"),
        FixQuality::Estimated => code("Estimated (DR) mode"),
        FixQuality::Manual => code("Manual input"),
        FixQuality::Simulation => code("Simulator mode"),
        FixQuality::Other(_) => Read::NotLive,
    }
}

fn method_word(mode: PositionMode) -> Option<&'static str> {
    Some(match mode {
        PositionMode::NotValid => "no GPS",
        PositionMode::Autonomous => "GNSS Fix",
        PositionMode::Differential => "DGNSS fix",
        PositionMode::Precise => "Precise GNSS",
        PositionMode::RtkInteger => "RTK fixed integer",
        PositionMode::RtkFloat => "RTK float",
        PositionMode::Estimated => "Estimated (DR) mode",
        PositionMode::Manual => "Manual input",
        PositionMode::Simulator => "Simulator mode",
        PositionMode::Other(_) => return None,
    })
}

fn mode_method(mode: Option<PositionMode>) -> Read {
    mode.map_or(Read::Absent, |mode| {
        method_word(mode).map_or(Read::NotLive, code)
    })
}

/// One word for the modes of all the systems of a GNS: what is not measured comes first, then the
/// best live mode.
fn gns_method(modes: &[PositionMode]) -> Read {
    const ORDER: [PositionMode; 8] = [
        PositionMode::Simulator,
        PositionMode::Manual,
        PositionMode::Estimated,
        PositionMode::RtkInteger,
        PositionMode::RtkFloat,
        PositionMode::Precise,
        PositionMode::Differential,
        PositionMode::Autonomous,
    ];
    // A GNS that is not void has a live system, so something is always found.
    ORDER
        .iter()
        .find(|mode| modes.contains(mode))
        .map_or(Read::NotLive, |&mode| mode_method(Some(mode)))
}

fn integrity(status: Option<NavigationStatus>) -> Read {
    match status {
        None => Read::Absent,
        Some(NavigationStatus::Safe) => code("Safe"),
        Some(NavigationStatus::Caution) => code("Caution"),
        Some(NavigationStatus::Unsafe) => code("Unsafe"),
        Some(NavigationStatus::NotValid) => code("no Integrity checking"),
    }
}

fn angle(value: Option<Angle>) -> Read {
    number(value.map(Angle::radians))
}

fn position(value: Option<Position>) -> Read {
    value.map_or(Read::Absent, |p| Read::Value(Value::Position(p)))
}

/// An angle from the bow in (-pi, pi], negative to port, whatever range the decoder uses.
fn wind_angle(value: Option<Angle>) -> Read {
    use std::f64::consts::{PI, TAU};
    number(value.map(|angle| {
        let radians = angle.radians();
        if radians > PI { radians - TAU } else { radians }
    }))
}

/// The magnetic heading of an HDG: the compass reading plus its deviation (east positive), in
/// [0, 2 pi). A compass that sends no deviation is taken as it is.
fn compass(hdg: &Hdg) -> Read {
    let deviation = hdg.deviation.map_or(0.0, Angle::radians);
    number(hdg.heading.map(|heading| {
        let radians = heading.radians() + deviation;
        radians.rem_euclid(std::f64::consts::TAU)
    }))
}

/// Not live wins over absent: a receiver that lost its fix sends empty fields.
fn if_live(live: bool, read: Read) -> Read {
    if live { read } else { Read::NotLive }
}

/// A mode that says the value is measured now, not estimated, typed in or simulated.
fn live(mode: PositionMode) -> bool {
    matches!(
        mode,
        PositionMode::Autonomous
            | PositionMode::Differential
            | PositionMode::RtkFloat
            | PositionMode::Precise
            | PositionMode::RtkInteger
    )
}

/// At least one system is live, and every other one is live or not used.
fn gns_live(modes: &[PositionMode]) -> bool {
    modes.iter().any(|&mode| live(mode))
        && modes
            .iter()
            .all(|&mode| live(mode) || mode == PositionMode::NotValid)
}

fn gga_live(quality: Option<FixQuality>) -> bool {
    matches!(
        quality,
        Some(
            FixQuality::Gps
                | FixQuality::Differential
                | FixQuality::RtkFixed
                | FixQuality::RtkFloat
        )
    )
}

// --- The two functions ----------------------------------------------------------------------------

/// The start of the name of every source on a connection.
fn source_prefix(origin: &Origin) -> String {
    format!("nmea0183:{}:", origin.as_str())
}

/// How the names of the sources of this sender start.
fn own_prefix(origin: &Origin) -> String {
    format!("{}{}", source_prefix(origin), origin.sender_part())
}

/// How the names of the sources of one further sender start: of its sentences, and of its
/// gateway's messages. Empty for the sender with the plain name, whose names have no part of their own.
pub(crate) fn sender_prefixes(origin: &Origin) -> Vec<String> {
    if origin.sender.is_none() {
        return Vec::new();
    }
    vec![own_prefix(origin), n2k::own_prefix(origin)]
}

/// The source of a sentence that arrived on `origin`: `nmea0183:gps1:GPGGA`.
pub(crate) fn source(origin: &Origin, talker: &str, sentence_type: &str) -> SourceId {
    SourceId::new(&format!("{}{talker}{sentence_type}", own_prefix(origin)))
}

/// What the store is told for one sentence that arrived on `origin`: one entry per row of its type
/// whose field is present or not live. Empty for a sentence without rows.
pub fn entries(sentence: &Sentence, origin: &Origin) -> Vec<Entry> {
    let sentence_type = sentence.sentence_type();
    let mut rows = ROWS
        .iter()
        .filter(|row| row.sentence == sentence_type)
        .peekable();
    if rows.peek().is_none() {
        return Vec::new();
    }
    let source = source(origin, sentence.talker(), sentence_type);
    rows.filter_map(|row| {
        let report = match (row.read)(sentence) {
            Read::Absent => return None,
            Read::NotLive => Report::NoValidData,
            Read::Value(value) => Report::good(value),
        };
        Some(Entry {
            // Every path of the table is valid (tested), so nothing is dropped here.
            key: Key::own(row.path).ok()?,
            source: source.clone(),
            report,
        })
    })
    .collect()
}

/// How the names of the sources of a connection start: of its sentences, and of its gateway's
/// messages.
pub fn source_prefixes(origin: &Origin) -> [String; 2] {
    [source_prefix(origin), n2k::source_prefix(origin)]
}

/// The store settings for these connections: the timeout of each path of the tables and the order of
/// its sources (SPEC-0169). By the tier of the connection, then the rank of the message, then NMEA
/// 2000 before NMEA 0183, then the connection in the order given (whoever the talker or the device
/// is).
///
/// Each NMEA 0183 connection is a device, as is each address on an NMEA 2000 one (SPEC-0064), and the
/// paths about the fix follow the position (SPEC-0063).
///
/// A source on a connection that is not in `origins` is never selected. With no origins at all there
/// is no order and there are no devices: only the timeouts are set, sources are taken in order of
/// arrival and nothing follows.
pub fn store_config(origins: &[Origin]) -> Config {
    store_config_with(origins, &[])
}

/// [`store_config`], with the paths that the user gave to transducers (SPEC-0075).
pub fn store_config_with(origins: &[Origin], assigned: &[assigned::Assignment]) -> Config {
    store_config_ranked(origins, assigned, true)
}

/// [`store_config_with`], with the variation of the magnetic model before every instrument or after
/// them all (SPEC-0148).
pub fn store_config_ranked(
    origins: &[Origin],
    assigned: &[assigned::Assignment],
    model_first: bool,
) -> Config {
    // For each path: its timeout, and (NMEA 2000, rank, sentence or PGN) of each row.
    type Sources = Vec<(bool, u8, String)>;
    let mut by_path: BTreeMap<&str, (Duration, Sources)> = BTreeMap::new();
    let nmea0183 = ROWS
        .iter()
        .map(|r| (r.path, r.timeout, (false, r.rank, r.sentence.to_owned())));
    let nmea2000 = n2k::ROWS
        .iter()
        .map(|r| (r.path, r.timeout, (true, r.rank, format!(":{}", r.pgn))));
    // After every row of its path: a sentence that names what it measures comes first.
    let users = assigned
        .iter()
        .map(|a| (a.path(), a.timeout(), (false, u8::MAX, "XDR".to_owned())));
    for (path, timeout, source) in nmea0183.chain(nmea2000).chain(users) {
        let entry = by_path.entry(path).or_insert((timeout, Vec::new()));
        entry.0 = entry.0.min(timeout);
        entry.1.push(source);
    }
    let mut config = Config::new().with_contracts().with_plausibility();
    for (path, (timeout, mut sources)) in by_path {
        // Numbered places that NMEA 2000 fills without a row, on paths that sentences or an assigned
        // transducer fill too (SPEC-0092, SPEC-0159).
        if n2k::power::may_fill(path) {
            sources.extend(n2k::power::PGNS.map(|pgn| (true, 1, format!(":{pgn}"))));
            // Or a J1939 engine's (SPEC-0196): one that is not listed is never selected.
            sources.extend(n2k::j1939::PGNS.map(|pgn| (true, 1, format!(":{pgn}"))));
            sources.extend([130_316, 130_312].map(|pgn| (true, 1, format!(":{pgn}"))));
        } else if path.starts_with("environment.inside.")
            && !n2k::ROWS.iter().any(|row| row.path == path)
        {
            sources.extend([130_316, 130_312, 130_313].map(|pgn| (true, 1, format!(":{pgn}"))));
        }
        // The paths and timeouts of the tables are valid (tested), so nothing is dropped here.
        let (Ok(key), Ok(settings)) = (Key::own(path), PathConfig::new(timeout)) else {
            continue;
        };
        let mut ordered: Vec<_> = sources
            .iter()
            .flat_map(|(second, rank, suffix)| {
                origins.iter().enumerate().map(move |(place, origin)| {
                    let order = (origin.tier, *rank, !*second, place);
                    let pattern = SourcePattern::Between {
                        prefix: if *second {
                            n2k::source_prefix(origin).into()
                        } else {
                            source_prefix(origin).into()
                        },
                        suffix: suffix.as_str().into(),
                    };
                    (order, pattern)
                })
            })
            .collect();
        ordered.sort_by_key(|&(order, _)| order);
        let priority: Vec<_> = ordered.into_iter().map(|(_, pattern)| pattern).collect();
        // A computed wind comes after every instrument (SPEC-0098). With no origins there is no
        // list, and a list of the computed source alone would shut every instrument out.
        let derived = match path {
            _ if origins.is_empty() => None,
            "environment.wind.angleTrueWater" | "environment.wind.speedTrue" => {
                Some(wind::WATER_SOURCE)
            }
            "environment.wind.directionTrue" | "environment.wind.speedOverGround" => {
                Some(wind::GROUND_SOURCE)
            }
            _ => None,
        };
        let mut priority = priority;
        priority.extend(derived.map(|name| SourcePattern::Exact(SourceId::new(name))));
        if path == "navigation.magneticVariation" && !origins.is_empty() {
            let model = SourcePattern::Exact(SourceId::new(variation::SOURCE));
            let place = if model_first { 0 } else { priority.len() };
            priority.insert(place, model);
        }
        config = config.with_path(key, settings.with_pattern_priority(priority));
    }
    // No instrument sends this one yet, so it has no row and no order.
    if let (Ok(key), Ok(settings)) = (
        Key::own("environment.wind.angleTrueGround"),
        PathConfig::new(Duration::from_secs(2)),
    ) {
        config = config.with_path(key, settings);
    }
    if origins.is_empty() {
        return config;
    }
    let devices = origins.iter().map(|origin| source_prefix(origin).into());
    config = config.with_devices(devices.collect());
    // A gateway connection carries many devices, told apart by their address.
    let gateways = origins
        .iter()
        .map(|origin| n2k::source_prefix(origin).into());
    config = config.with_addressed_devices(gateways.collect());
    for path in FOLLOW_THE_POSITION {
        // The list is valid (tested), so nothing is dropped here.
        if let (Ok(key), Ok(position)) = (Key::own(path), Key::own("navigation.position"))
            && let Ok(following) = config.clone().with_following(key, position)
        {
            config = following;
        }
    }
    config
}

#[cfg(test)]
mod tests;
