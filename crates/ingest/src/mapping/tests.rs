//! Tests for SPEC-0031 (which sentence field fills which path of the store) and SPEC-0053 (the
//! codes among them: the method of the fix and its integrity).
//!
//! [`cases`] is the table of the spec, transcribed by hand with an example sentence and its value for
//! each row; the values are literals with their unit conversions written out, never computed with the
//! code under test. The example bodies are those of `nmea0183/parse/tests.rs`.

use std::collections::{BTreeMap, BTreeSet};

use engine_api::{Freshness, Monotonic, Quality};
use geodesy::Position;
use navcore::contract::Contract;
use navcore::store::Clock;
use navcore::store::ManualClock;
use navcore::store::Snapshot;
use navcore::store::Store;
use proptest::prelude::*;

use super::*;
use crate::nmea0183::checksum;
use crate::nmea0183::parse::parse;

// --- The table of the spec, as data ---------------------------------------------------------------

/// The RMC example with the mode and the navigational status filled.
const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W,A,S";
const GGA: &str = "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,2.5,0120";
const GLL: &str = "GPGLL,4807.038,N,01131.000,E,123519,A,A";
/// The GNS example with the differential age, station and navigational status filled.
const GNS: &str = "GNGNS,123519.00,4807.038,N,01131.000,E,AD,12,0.9,545.4,46.9,2.5,0120,S";
const VTG: &str = "GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,A";
const HDG: &str = "HCHDG,98.3,1.2,E,12.6,W";
const HDM: &str = "HCHDM,98.3,M";
const HDT: &str = "HEHDT,274.07,T";
const THS: &str = "GPTHS,338.0,A";
const VHW: &str = "IIVHW,054.7,T,034.4,M,05.5,N,10.2,K";
const ROT: &str = "HEROT,-11.2,A";
const RSA: &str = "ERRSA,-5.0,A,3.5,A";
const VLW: &str = "VWVLW,123.4,N,5.6,N,200.0,N,7.8,N";
const DPT: &str = "SDDPT,10.5,0.5";
/// The offset is to the keel.
const DPT_KEEL: &str = "SDDPT,10.5,-1.5";
const ZDA: &str = "GPZDA,123519.00,23,03,1994,00,00";
const VDR: &str = "IIVDR,270.0,T,265.0,M,1.2,N";
const XDR: &str = "IIXDR,A,-3.0,D,ROLL,A,1.5,D,PTCH,C,21.5,C,AirTemp,C,18.2,C,WTHI,P,1.013,B,Barometer,L,35.0,S,SALT";
const ENGINES: [&str; 5] = [
    "IIRPM,E,0,1800.0,,A",
    "IIRPM,E,1,1800.0,,A",
    "IIRPM,E,2,1800.0,,A",
    "IIRPM,E,3,1800.0,,A",
    "IIRPM,E,4,1800.0,,A",
];
const SHAFTS: [&str; 5] = [
    "IIRPM,S,0,740.0,50.0,A",
    "IIRPM,S,1,740.0,50.0,A",
    "IIRPM,S,2,740.0,50.0,A",
    "IIRPM,S,3,740.0,50.0,A",
    "IIRPM,S,4,740.0,50.0,A",
];
const DBT: &str = "SDDBT,34.4,f,10.5,M,5.7,F";
const DBK: &str = "SDDBK,34.4,f,10.5,M,5.7,F";
const DBS: &str = "SDDBS,34.4,f,10.5,M,5.7,F";
const GST: &str = "GPGST,123519.00,1.6,2.4,1.5,87.0,2.1,1.7,3.9";
const VBW: &str = "VMVBW,5.1,-0.2,A,5.4,0.3,A";
const PHTRO: &str = "PHTRO,10.37,P,2.50,T";
const PSXN: &str = "PSXN,23,0.30,-0.97,298.57,0.13";
const PRDID: &str = "PRDID,-10.37,2.34,230.34";
const PFEC: &str = "PFEC,GPatt,298.5,+01.2,-03.4";
const SKPDPT: &str = "PSKPDPT,0002.5,+01.0,0010,9,03,FWD";
const SKPDPT_KEEL: &str = "PSKPDPT,0002.5,-01.0,0010,9,03,FWD";
const PNKEP_SPEED: &str = "PNKEP,01,8.3,N,15.4,K";
const PNKEP_TACK: &str = "PNKEP,02,344.4";
const PNKEP_ANGLE: &str = "PNKEP,03,152.0,55.2,67.1";
const VPW: &str = "IIVPW,4.5,N,2.3,M";
const PGRME: &str = "PGRME,15.0,M,22.0,M,26.0,M";
const GSA: &str = "GPGSA,A,3,04,05,09,12,24,,,,,,,,2.1,1.2,1.7";
/// The apparent wind.
const MWV_R: &str = "WIMWV,045.0,R,12.5,N,A";
/// The true wind.
const MWV_T: &str = "WIMWV,120.0,T,10.0,N,A";
const MWD: &str = "IIMWD,270.0,T,262.5,M,12.5,N,6.4,M";
const VWR: &str = "IIVWR,075.0,R,12.5,N,6.4,M,23.2,K";
const VWT: &str = "IIVWT,75.0,R,1.0,N,0.51,M,1.85,K";
const MTW: &str = "IIMTW,18.5,C";
const MTA: &str = "WIMTA,21.5,C";
const MDA: &str = "WIMDA,29.92,I,1.013,B,21.5,C,18.2,C,65,,14.3,C,270,T,265,M,12.0,N,6.2,M";

/// Sentences that decode and have no row.
const WITHOUT_ROWS: [&str; 6] = [
    "GPGBS,123519.00,1.4,1.3,3.1,03,,-21.4,3.8",
    // The angle of a propeller, which has no name that says what it is.
    "IIXDR,A,12.0,D,PROP",
    "IIOSD,274.1,A,270.5,W,5.5,W,090.0,0.8,N",
    "ECAPB,A,A,0.25,L,N,V,V,087.5,T,MARK1,090.0,T,092.0,T",
    "GNTXT,01,01,02,u-blox AG - www.u-blox.com",
    // A type the decoder does not know.
    "GPXYZ,1,2,3",
];

/// Metres per second in a knot, radians in a degree, kelvin at 0 degrees Celsius.
const KN: f64 = 1852.0 / 3600.0;
const DEG: f64 = std::f64::consts::PI / 180.0;
const ZERO_C: f64 = 273.15;

/// What the store must be told about a path.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Want {
    Num(f64),
    /// Latitude and longitude in degrees.
    Pos(f64, f64),
    Code(&'static str),
    /// Milliseconds since 1970.
    Time(i64),
    NoData,
}
use Want::{Code, NoData, Num, Pos, Time};

/// 48 degrees 07.038 minutes north, 11 degrees 31.000 minutes east.
const FIX: Want = Pos(48.0 + 7.038 / 60.0, 11.0 + 31.0 / 60.0);

/// 1994-03-23 12:35:19 UTC.
const WHEN: Want = Time(764_426_119_000);

const POSITION: &str = "navigation.position";
const ALTITUDE: &str = "navigation.gnss.antennaAltitude";
const METHOD: &str = "navigation.gnss.methodQuality";
const INTEGRITY: &str = "navigation.gnss.integrity";
const VDOP: &str = "navigation.gnss.verticalDilution";
const DIMENSION: &str = "navigation.gnss.fixDimension";

const ST_DEPTH: &str = "STALK,00,02,00,64,00";
const ST_ANGLE: &str = "STALK,10,01,00,50";
const ST_WIND: &str = "STALK,11,01,0C,05";
const ST_STW: &str = "STALK,20,01,41,00";
const ST_LOGS: &str = "STALK,25,04,39,30,10,27,00";
const ST_WATER: &str = "STALK,27,01,2C,01";
const ST_SOG: &str = "STALK,52,01,41,00";
const ST_COG: &str = "STALK,53,E0,05";
const ST_PILOT: &str = "STALK,84,56,0A,00,00,00,FE,00,00";
const ST_VARIATION: &str = "STALK,99,00,05";

/// One row of the spec's table and what it reads in an example.
struct Case {
    body: &'static str,
    path: &'static str,
    timeout: u64,
    rank: u8,
    /// The fields that hold the value, counted from 0 after the address: empty, the row is absent.
    fields: &'static [usize],
    want: Want,
}

impl Case {
    fn sentence(&self) -> &'static str {
        // A proprietary sentence is named by what follows its P (PGRME, PSXN,23).
        match self.body.strip_prefix('P') {
            Some(rest) => ROWS
                .iter()
                .map(|row| row.sentence)
                .find(|name| rest.starts_with(name))
                .unwrap_or(""),
            None => &self.body[2..5],
        }
    }
}

#[rustfmt::skip]
fn cases() -> Vec<Case> {
    let case = |body, path, timeout, rank, fields, want| Case { body, path, timeout, rank, fields, want };
    vec![
        // Position and motion over the ground.
        case(GGA, "navigation.position", 5, 1, &[1, 2, 3, 4], FIX),
        case(GNS, "navigation.position", 5, 2, &[1, 2, 3, 4], FIX),
        case(RMC, "navigation.position", 5, 3, &[2, 3, 4, 5], FIX),
        case(GLL, "navigation.position", 5, 4, &[0, 1, 2, 3], FIX),
        case(RMC, "navigation.speedOverGround", 5, 1, &[6], Num(22.4 * KN)),
        case(VTG, "navigation.speedOverGround", 5, 2, &[4, 6], Num(5.5 * KN)),
        case(RMC, "navigation.courseOverGroundTrue", 5, 1, &[7], Num(84.4 * DEG)),
        case(VTG, "navigation.courseOverGroundTrue", 5, 2, &[0], Num(54.7 * DEG)),
        case(VTG, "navigation.courseOverGroundMagnetic", 5, 1, &[2], Num(34.4 * DEG)),
        case(RMC, "navigation.magneticVariation", 5, 1, &[9], Num(-3.1 * DEG)),
        case(HDG, "navigation.magneticVariation", 5, 2, &[3], Num(-12.6 * DEG)),
        // GNSS quality.
        case(GGA, "navigation.gnss.satellites", 10, 1, &[6], Num(8.0)),
        case(GNS, "navigation.gnss.satellites", 10, 2, &[6], Num(12.0)),
        case(GGA, "navigation.gnss.horizontalDilution", 10, 1, &[7], Num(0.9)),
        case(GNS, "navigation.gnss.horizontalDilution", 10, 2, &[7], Num(0.9)),
        case(GSA, "navigation.gnss.horizontalDilution", 10, 3, &[15], Num(1.2)),
        case(GSA, "navigation.gnss.positionDilution", 10, 1, &[14], Num(2.1)),
        // SPEC-0179.
        case(GSA, VDOP, 10, 1, &[16], Num(1.7)),
        // The two-axis log (SPEC-0182, criterion 1).
        case(VBW, "navigation.speedThroughWater", 2, 2, &[0, 2], Num(5.1 * KN)),
        case(VBW, "navigation.speedThroughWaterTransverse", 2, 1, &[1, 2], Num(-0.2 * KN)),
        case(VBW, "navigation.speedOverGround", 5, 3, &[3, 4, 5], Num((5.4 * KN).hypot(0.3 * KN))),
        // Sentences of one maker (SPEC-0183).
        case(PHTRO, "navigation.attitude.pitch", 2, 2, &[0, 1], Num(-10.37 * DEG)),
        case(PHTRO, "navigation.attitude.roll", 2, 2, &[2, 3], Num(-2.50 * DEG)),
        case(PSXN, "navigation.attitude.roll", 2, 3, &[1], Num(-0.30 * DEG)),
        case(PSXN, "navigation.attitude.pitch", 2, 3, &[2], Num(-0.97 * DEG)),
        case(PSXN, "navigation.headingTrue", 2, 4, &[3], Num(298.57 * DEG)),
        case(PSXN, "environment.heave", 2, 1, &[4], Num(-0.13)),
        case(PRDID, "navigation.headingTrue", 2, 5, &[2], Num(230.34 * DEG)),
        case(PFEC, "navigation.headingTrue", 2, 6, &[1], Num(298.5 * DEG)),
        case(SKPDPT, "environment.depth.belowTransducer", 5, 3, &[0], Num(2.5)),
        case(SKPDPT, "environment.depth.belowSurface", 5, 3, &[0, 1], Num(3.5)),
        case(SKPDPT, "environment.depth.surfaceToTransducer", 5, 2, &[1], Num(1.0)),
        case(SKPDPT_KEEL, "environment.depth.belowKeel", 5, 3, &[0, 1], Num(1.5)),
        case(SKPDPT_KEEL, "environment.depth.transducerToKeel", 5, 2, &[1], Num(1.0)),
        // SeaTalk datagrams (SPEC-0215, criterion 3).
        case(ST_DEPTH, "environment.depth.belowTransducer", 5, 4, &[3, 4], Num(10.0 * 0.3048)),
        case(ST_ANGLE, "environment.wind.angleApparent", 2, 3, &[2, 3], Num(40.0 * DEG)),
        case(ST_WIND, "environment.wind.speedApparent", 2, 3, &[2, 3], Num(12.5 * KN)),
        case(ST_STW, "navigation.speedThroughWater", 2, 3, &[2, 3], Num(6.5 * KN)),
        case(ST_LOGS, "navigation.log", 30, 2, &[2, 3], Num(1234.5 * 1852.0)),
        case(ST_LOGS, "navigation.trip.log", 30, 2, &[4, 5], Num(100.0 * 1852.0)),
        case(ST_WATER, "environment.water.temperature", 60, 4, &[2, 3], Num(293.15)),
        case(ST_SOG, "navigation.speedOverGround", 5, 4, &[2, 3], Num(6.5 * KN)),
        case(ST_COG, "navigation.courseOverGroundMagnetic", 5, 2, &[2], Num(191.5 * DEG)),
        case(ST_PILOT, "navigation.headingMagnetic", 2, 4, &[2], Num(111.0 * DEG)),
        case(ST_PILOT, "steering.rudderAngle", 2, 2, &[6], Num(-2.0 * DEG)),
        case(ST_VARIATION, "navigation.magneticVariation", 5, 3, &[2], Num(-5.0 * DEG)),
        case(PNKEP_SPEED, "performance.targetSpeed", 5, 1, &[1, 3], Num(8.3 * KN)),
        case(PNKEP_TACK, "performance.tackMagnetic", 5, 1, &[1], Num(344.4 * DEG)),
        case(PNKEP_ANGLE, "performance.targetAngle", 5, 1, &[1], Num(152.0 * DEG)),
        case(VPW, "performance.velocityMadeGood", 5, 1, &[0, 2], Num(4.5 * KN)),
        // The error of the position (SPEC-0181).
        case(GST, "navigation.gnss.positionError", 10, 1, &[5, 6], Num(2.701_851_217_221_259)),
        case(PGRME, "navigation.gnss.positionError", 10, 2, &[0], Num(15.0)),
        case(GSA, DIMENSION, 10, 1, &[1], Code("3D")),
        case(GGA, "navigation.gnss.antennaAltitude", 10, 1, &[8], Num(545.4)),
        case(GNS, "navigation.gnss.antennaAltitude", 10, 2, &[8], Num(545.4)),
        case(GGA, "navigation.gnss.geoidalSeparation", 10, 1, &[10], Num(46.9)),
        case(GNS, "navigation.gnss.geoidalSeparation", 10, 2, &[9], Num(46.9)),
        case(GNS, "navigation.gnss.differentialAge", 10, 1, &[10], Num(2.5)),
        case(GGA, "navigation.gnss.differentialAge", 10, 2, &[12], Num(2.5)),
        // A station counts only with an age.
        case(GNS, "navigation.gnss.differentialReference", 10, 1, &[10, 11], Num(120.0)),
        case(GGA, "navigation.gnss.differentialReference", 10, 2, &[12, 13], Num(120.0)),
        // Date and time.
        case(RMC, "navigation.datetime", 5, 1, &[0, 8], WHEN),
        case(ZDA, "navigation.datetime", 5, 2, &[0, 1, 2, 3], WHEN),
        // Codes (SPEC-0053). The GNS modes are `AD`: the best live one is `D`.
        case(GGA, METHOD, 5, 1, &[5], Code("GNSS Fix")),
        case(GNS, METHOD, 5, 2, &[5], Code("DGNSS fix")),
        case(RMC, METHOD, 5, 3, &[11], Code("GNSS Fix")),
        case(GLL, METHOD, 5, 4, &[6], Code("GNSS Fix")),
        case(GNS, INTEGRITY, 5, 1, &[12], Code("Safe")),
        case(RMC, INTEGRITY, 5, 2, &[12], Code("Safe")),
        // Heading, turn and rudder.
        case(THS, "navigation.headingTrue", 2, 1, &[0], Num(338.0 * DEG)),
        case(HDT, "navigation.headingTrue", 2, 2, &[0], Num(274.07 * DEG)),
        case(VHW, "navigation.headingTrue", 2, 3, &[0], Num(54.7 * DEG)),
        case(HDM, "navigation.headingMagnetic", 2, 1, &[0], Num(98.3 * DEG)),
        // The compass reads 98.3 and deviates 1.2 east.
        case(HDG, "navigation.headingMagnetic", 2, 2, &[0], Num(99.5 * DEG)),
        case(VHW, "navigation.headingMagnetic", 2, 3, &[2], Num(34.4 * DEG)),
        case(HDG, "navigation.magneticDeviation", 2, 1, &[1], Num(1.2 * DEG)),
        // Degrees per minute.
        case(ROT, "navigation.rateOfTurn", 2, 1, &[0], Num(-11.2 * DEG / 60.0)),
        case(RSA, "steering.rudderAngle", 2, 1, &[0], Num(-5.0 * DEG)),
        // Speed through the water and the log.
        case(VHW, "navigation.speedThroughWater", 2, 1, &[4, 6], Num(5.5 * KN)),
        case(VLW, "navigation.log", 30, 1, &[0], Num(123.4 * 1852.0)),
        case(VLW, "navigation.trip.log", 30, 1, &[2], Num(5.6 * 1852.0)),
        // Depth.
        case(DPT, "environment.depth.belowTransducer", 5, 1, &[0], Num(10.5)),
        case(DBT, "environment.depth.belowTransducer", 5, 2, &[0, 2, 4], Num(10.5)),
        case(DBK, "environment.depth.belowKeel", 5, 1, &[0, 2, 4], Num(10.5)),
        case(DBS, "environment.depth.belowSurface", 5, 1, &[0, 2, 4], Num(10.5)),
        case(DPT, "environment.depth.belowSurface", 5, 2, &[0, 1], Num(11.0)),
        case(DPT_KEEL, "environment.depth.belowKeel", 5, 2, &[0, 1], Num(9.0)),
        case(DPT, "environment.depth.surfaceToTransducer", 5, 1, &[1], Num(0.5)),
        case(DPT_KEEL, "environment.depth.transducerToKeel", 5, 1, &[1], Num(1.5)),
        // Current.
        case(VDR, "environment.current.setTrue", 5, 1, &[0], Num(270.0 * DEG)),
        case(VDR, "environment.current.setMagnetic", 5, 1, &[2], Num(265.0 * DEG)),
        case(VDR, "environment.current.drift", 5, 1, &[4], Num(1.2 * KN)),
        // Transducers.
        case(XDR, "navigation.attitude.roll", 2, 1, &[1], Num(-3.0 * DEG)),
        case(XDR, "navigation.attitude.pitch", 2, 1, &[5], Num(1.5 * DEG)),
        case(XDR, "environment.outside.temperature", 60, 3, &[9], Num(21.5 + ZERO_C)),
        case(XDR, "environment.water.temperature", 60, 3, &[13], Num(18.2 + ZERO_C)),
        case(XDR, "environment.outside.pressure", 60, 2, &[17], Num(101_300.0)),
        case(XDR, "environment.water.salinity", 60, 1, &[21], Num(0.035)),
        // Engines and shafts.
        case(ENGINES[0], "propulsion.engine0.revolutions", 5, 1, &[2], Num(30.0)),
        case(ENGINES[1], "propulsion.engine1.revolutions", 5, 1, &[2], Num(30.0)),
        case(ENGINES[2], "propulsion.engine2.revolutions", 5, 1, &[2], Num(30.0)),
        case(ENGINES[3], "propulsion.engine3.revolutions", 5, 1, &[2], Num(30.0)),
        case(ENGINES[4], "propulsion.engine4.revolutions", 5, 1, &[2], Num(30.0)),
        case(SHAFTS[0], "propulsion.shaft0.revolutions", 5, 1, &[2], Num(740.0 / 60.0)),
        case(SHAFTS[1], "propulsion.shaft1.revolutions", 5, 1, &[2], Num(740.0 / 60.0)),
        case(SHAFTS[2], "propulsion.shaft2.revolutions", 5, 1, &[2], Num(740.0 / 60.0)),
        case(SHAFTS[3], "propulsion.shaft3.revolutions", 5, 1, &[2], Num(740.0 / 60.0)),
        case(SHAFTS[4], "propulsion.shaft4.revolutions", 5, 1, &[2], Num(740.0 / 60.0)),
        // Wind.
        case(MWV_R, "environment.wind.angleApparent", 2, 1, &[0], Num(45.0 * DEG)),
        case(VWR, "environment.wind.angleApparent", 2, 2, &[0], Num(75.0 * DEG)),
        case(MWV_R, "environment.wind.speedApparent", 2, 1, &[2], Num(12.5 * KN)),
        case(VWR, "environment.wind.speedApparent", 2, 2, &[2, 4, 6], Num(12.5 * KN)),
        case(MWV_T, "environment.wind.angleTrueWater", 2, 1, &[0], Num(120.0 * DEG)),
        case(VWT, "environment.wind.angleTrueWater", 2, 2, &[0], Num(75.0 * DEG)),
        case(MWV_T, "environment.wind.speedTrue", 2, 1, &[2], Num(10.0 * KN)),
        case(VWT, "environment.wind.speedTrue", 2, 2, &[2, 4, 6], Num(1.0 * KN)),
        case(MWD, "environment.wind.directionTrue", 2, 1, &[0], Num(270.0 * DEG)),
        case(MDA, "environment.wind.directionTrue", 2, 2, &[12], Num(270.0 * DEG)),
        case(MWD, "environment.wind.directionMagnetic", 2, 1, &[2], Num(262.5 * DEG)),
        case(MDA, "environment.wind.directionMagnetic", 2, 2, &[14], Num(265.0 * DEG)),
        case(MWD, "environment.wind.speedOverGround", 2, 1, &[4, 6], Num(12.5 * KN)),
        case(MDA, "environment.wind.speedOverGround", 2, 2, &[16, 18], Num(12.0 * KN)),
        // Water, air and pressure.
        case(MTW, "environment.water.temperature", 60, 1, &[0], Num(18.5 + ZERO_C)),
        case(MDA, "environment.water.temperature", 60, 2, &[6], Num(18.2 + ZERO_C)),
        case(MTA, "environment.outside.temperature", 60, 1, &[0], Num(21.5 + ZERO_C)),
        case(MDA, "environment.outside.temperature", 60, 2, &[4], Num(21.5 + ZERO_C)),
        // Inches of mercury.
        case(MDA, "environment.outside.pressure", 60, 1, &[0, 2], Num(29.92 * 3386.389)),
        case(MDA, "environment.outside.relativeHumidity", 60, 1, &[8], Num(0.65)),
        case(MDA, "environment.outside.dewPointTemperature", 60, 1, &[10], Num(14.3 + ZERO_C)),
    ]
}

// --- Helpers --------------------------------------------------------------------------------------

fn sentence(body: &str) -> Sentence {
    parse(&format!("${body}*{:02X}", checksum(body)))
        .unwrap_or_else(|error| panic!("{body} does not parse: {error:?}"))
}

/// The entries of a body that arrived on `gps1`.
fn entries_of(body: &str) -> Vec<Entry> {
    entries(&sentence(body), &Origin::new("gps1"))
}

/// The body with the given fields (counted from 0 after the address) replaced.
fn with_fields(body: &str, fields: &[usize], text: &str) -> String {
    let mut parts: Vec<&str> = body.split(',').collect();
    for &field in fields {
        parts[field + 1] = text;
    }
    parts.join(",")
}

/// The distinct example bodies of the table.
fn bodies() -> BTreeSet<&'static str> {
    cases().iter().map(|case| case.body).collect()
}

/// What the table says an example body gives.
fn wants(body: &str) -> Vec<(&'static str, Want)> {
    wants_without(body, &[])
}

/// The same with these fields empty: the rows that read one of them are absent.
fn wants_without(body: &str, empty: &[usize]) -> Vec<(&'static str, Want)> {
    let mut cases = cases();
    for (first, keel) in [(DPT, DPT_KEEL), (SKPDPT, SKPDPT_KEEL)] {
        if body == keel {
            // Its first row is that of the other sentence.
            cases.retain(|case| case.body != first || case.fields == [0]);
            cases
                .iter_mut()
                .for_each(|case| case.body = body_or(case.body, first, keel));
        }
    }
    cases
        .iter()
        .filter(|case| case.body == body)
        .filter(|case| !case.fields.iter().any(|field| empty.contains(field)))
        .map(|case| (case.path, case.want))
        .collect()
}

fn body_or(body: &'static str, from: &str, to: &'static str) -> &'static str {
    if body == from { to } else { body }
}

/// "No valid data" on every row of a sentence type.
fn all_no_data(sentence: &str) -> Vec<(&'static str, Want)> {
    cases()
        .iter()
        .filter(|case| case.sentence() == sentence)
        .map(|case| (case.path, NoData))
        .collect()
}

/// `wants` with "no valid data" for the position and the altitude, which are one fix.
fn without_fix(mut wants: Vec<(&'static str, Want)>) -> Vec<(&'static str, Want)> {
    for (path, want) in &mut wants {
        if [POSITION, ALTITUDE].contains(path) {
            *want = NoData;
        }
    }
    wants
}

/// `wants` with this `methodQuality`, or without the path.
fn with_method(
    mut wants: Vec<(&'static str, Want)>,
    method: Option<Want>,
) -> Vec<(&'static str, Want)> {
    wants.retain(|(path, _)| *path != METHOD);
    wants.extend(method.map(|want| (METHOD, want)));
    wants
}

/// The word of `methodQuality` for a mode letter, as the table of SPEC-0053 has it.
fn mode_word(letter: &str) -> &'static str {
    match letter {
        "N" => "no GPS",
        "A" => "GNSS Fix",
        "D" => "DGNSS fix",
        "P" => "Precise GNSS",
        "R" => "RTK fixed integer",
        "F" => "RTK float",
        "E" => "Estimated (DR) mode",
        "M" => "Manual input",
        "S" => "Simulator mode",
        other => panic!("no word for the mode {other}"),
    }
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0)
}

fn agrees(report: &Report, want: Want) -> bool {
    match (report, want) {
        (Report::NoValidData, NoData) => true,
        (Report::Value { value, quality }, want) if *quality == Quality::Good => {
            match (value, want) {
                (Value::Number(number), Num(expected)) => close(*number, expected),
                (Value::Code(code), Code(expected)) => *code == expected,
                (Value::Time(time), Time(expected)) => *time == expected,
                (Value::Position(p), Pos(latitude, longitude)) => {
                    close(p.latitude_degrees(), latitude) && close(p.longitude_degrees(), longitude)
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// Asserts that a body gives exactly these entries, in any order.
fn assert_entries(body: &str, mut expected: Vec<(&str, Want)>) {
    let mut actual = entries_of(body);
    actual.sort_by(|a, b| a.key.cmp(&b.key));
    expected.sort_by_key(|(path, _)| *path);
    let paths = |entries: &[Entry]| -> Vec<String> {
        let text = |entry: &Entry| entry.key.path.as_str().to_owned();
        entries.iter().map(text).collect()
    };
    let expected_paths: Vec<&str> = expected.iter().map(|(path, _)| *path).collect();
    assert_eq!(paths(&actual), expected_paths, "the paths of {body}");
    for (entry, (path, want)) in actual.iter().zip(expected) {
        assert!(
            agrees(&entry.report, want),
            "{body}, {path}: got {:?}, expected {want:?}",
            entry.report
        );
    }
}

/// A store built from `store_config`, with its clock.
struct Rig {
    clock: ManualClock,
    store: Store,
}

impl Rig {
    fn new(origins: &[&str]) -> Self {
        let origins: Vec<Origin> = origins.iter().map(|name| Origin::new(name)).collect();
        Self {
            clock: ManualClock::new(),
            store: Store::new(store_config(&origins)),
        }
    }

    /// Applies a sentence now.
    fn receive(&mut self, origin: &str, body: &str) {
        for entry in entries(&sentence(body), &Origin::new(origin)) {
            self.store
                .apply(self.clock.now(), &entry.key, &entry.source, entry.report);
        }
    }

    /// Moves the clock to a time, ticks and returns the snapshot.
    fn tick_at(&mut self, millis: u64) -> Arc<Snapshot> {
        self.clock.set(Monotonic::from_millis(millis));
        self.store.tick(self.clock.now());
        self.store.cell().load()
    }
}

fn own(path: &str) -> Key {
    Key::own(path).expect("a valid path")
}

/// The source whose position is selected after these sentences arrived, in this order, at one time.
fn selected(origins: &[&str], arrivals: &[(&str, &str)]) -> Option<String> {
    let mut rig = Rig::new(origins);
    for (origin, body) in arrivals {
        rig.receive(origin, body);
    }
    let snapshot = rig.tick_at(0);
    assert_eq!(
        snapshot.sources(&own(POSITION), Monotonic::ZERO).len(),
        arrivals.len(),
        "every source is kept as a reading, selected or not: {arrivals:?}"
    );
    let source = snapshot.selected(&own(POSITION));
    source.map(|source| source.as_str().to_owned())
}

// SPEC-0183, criterion 2: a name that ends in another sentence's type does not take its rank.
#[test]
fn a_pskpdpt_is_not_ranked_as_a_dpt() {
    let mut rig = Rig::new(&["a", "b"]);
    rig.receive("a", SKPDPT);
    rig.receive("b", "SDDBT,8.2,f,2.5,M,1.4,F");
    let snapshot = rig.tick_at(0);
    let selected = snapshot.selected(&own("environment.depth.belowTransducer"));
    assert_eq!(selected.map(|s| s.as_str()), Some("nmea0183:b:SDDBT"));
}

// SPEC-0182, criterion 3: a ground speed needs both components and a good status.
#[test]
fn a_vbw_with_one_ground_component_or_a_void_status_gives_no_ground_speed() {
    let ground = |body: &str| {
        entries_of(body)
            .into_iter()
            .find(|entry| entry.key.path.as_str() == "navigation.speedOverGround")
    };
    assert!(ground(VBW).is_some_and(|e| !agrees(&e.report, Want::NoData)));
    for body in [
        with_fields(VBW, &[3], ""),
        with_fields(VBW, &[4], ""),
        with_fields(VBW, &[5], "V"),
    ] {
        assert!(
            ground(&body).is_none_or(|e| agrees(&e.report, Want::NoData)),
            "{body}"
        );
    }
}

// --- The table ------------------------------------------------------------------------------------

/// The rows of proprietary sentences, whose names are not three letters after a talker.
const PROPRIETARY: [&str; 10] = [
    "GRME",
    "HTRO",
    "SXN,23",
    "RDID",
    "FEC,GPatt",
    "SKPDPT",
    "NKEP,01",
    "NKEP,02",
    "NKEP,03",
    "GRMZ",
];

// Criterion 1.
#[test]
fn the_table_is_well_formed() {
    assert!(!ROWS.is_empty(), "the table has rows");
    let mut seen = BTreeSet::new();
    let mut by_path: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for row in ROWS {
        assert!(Key::own(row.path).is_ok(), "not a path: {row:?}");
        assert!(!row.timeout.is_zero(), "no timeout: {row:?}");
        assert!(!row.field.is_empty(), "no field: {row:?}");
        assert!(
            seen.insert((row.sentence, row.field, row.path)),
            "twice in the table: {row:?}"
        );
        // A supported type may reject an empty sentence, but it is never `Unsupported`.
        // A proprietary name is what follows the P of its address.
        let talker = match row.sentence {
            name if PROPRIETARY.contains(&name) => "P",
            // Only the converter's address carries SeaTalk (SPEC-0215).
            "ALK" => "ST",
            _ => "GP",
        };
        let body = format!("{talker}{},", row.sentence);
        let parsed = parse(&format!("${body}*{:02X}", checksum(&body)));
        assert!(
            !matches!(parsed, Ok(Sentence::Unsupported(_))),
            "not a supported sentence: {row:?}"
        );
        by_path.entry(row.path).or_default().push(row);
    }
    for (path, rows) in by_path {
        let mut ranks: Vec<usize> = rows.iter().map(|row| usize::from(row.rank)).collect();
        ranks.sort_unstable();
        let expected: Vec<usize> = (1..=rows.len()).collect();
        assert_eq!(ranks, expected, "the ranks of {path}");
        assert!(
            rows.iter().all(|row| row.timeout == rows[0].timeout),
            "the rows of {path} do not have one timeout"
        );
    }
}

// Criterion 12: a row without a case, or a case without a row, fails here.
#[test]
fn every_row_is_covered_by_a_test_case() {
    let mut rows: Vec<_> = ROWS
        .iter()
        .map(|row| (row.sentence, row.path, row.timeout, row.rank))
        .collect();
    let mut expected: Vec<_> = cases()
        .iter()
        .map(|case| {
            let timeout = Duration::from_secs(case.timeout);
            (case.sentence(), case.path, timeout, case.rank)
        })
        .collect();
    rows.sort_unstable();
    expected.sort_unstable();
    assert_eq!(rows, expected);
}

// --- Entries --------------------------------------------------------------------------------------

// Criterion 2.
#[test]
fn every_row_fills_its_path_from_an_example_sentence() {
    for body in bodies() {
        assert_entries(body, wants(body));
    }
}

// Criterion 3. The values are left in the void sentences, so a leak would show.
#[test]
fn a_void_sentence_gives_no_valid_data_on_every_row() {
    for body in [
        with_fields(RMC, &[1], "V"),
        with_fields(VTG, &[8], "N"),
        with_fields(GLL, &[5], "V"),
        with_fields(GNS, &[5], "N"),
        with_fields(GNS, &[5], ""),
        // Not a defined mode.
        with_fields(GNS, &[5], "X"),
        with_fields(THS, &[1], "V"),
        with_fields(ROT, &[1], "V"),
        // A void MWV that names no reference voids all four of its rows (criterion 19 for the others).
        with_fields(MWV_T, &[1, 4], ""),
        with_fields(with_fields(MWV_T, &[1], "X").as_str(), &[4], "V"),
    ] {
        assert_entries(&body, all_no_data(&body[2..5]));
    }
}

// Criterion 4.
#[test]
fn a_mode_that_is_not_live_gives_no_valid_data() {
    // The example, the mode's field and the live letters. An empty mode is the sentence of an older
    // device; a THS has no mode of a differential or a precise fix.
    for (body, mode, live) in [
        (GLL, 6, "ADFPR"),
        (RMC, 11, "ADFPR"),
        (VTG, 8, "ADFPR"),
        (THS, 1, "A"),
    ] {
        // Only GLL and RMC have a `methodQuality` row (SPEC-0053).
        let has_method = [GLL, RMC].contains(&body);
        for letter in ('A'..='Z').map(String::from) {
            let edited = with_fields(body, &[mode], &letter);
            // An unknown letter has no word; it takes the last branch, which does not use this.
            let method =
                (has_method && "ADFPREMSN".contains(&letter)).then(|| Code(mode_word(&letter)));
            if live.contains(&letter) {
                let wants = wants(body);
                if has_method {
                    assert_entries(&edited, with_method(wants, method));
                } else {
                    assert_entries(&edited, wants);
                }
            } else if body == GLL && "EMS".contains(&letter) {
                // Not void: the sentence still says how the position was made.
                assert_entries(&edited, with_method(all_no_data("GLL"), method));
            } else {
                assert_entries(&edited, all_no_data(&body[2..5]));
            }
        }
    }
    assert_entries(&with_fields(GLL, &[6], ""), with_method(wants(GLL), None));
    assert_entries(&with_fields(VTG, &[8], ""), wants(VTG));
    assert_entries(&with_fields(THS, &[1], ""), all_no_data("THS"));
}

// Criterion 5.
#[test]
fn a_gns_with_several_modes() {
    let gns = |modes| with_fields(GNS, &[5], modes);
    for (modes, word) in [
        ("AN", "GNSS Fix"),
        ("DA", "DGNSS fix"),
        ("NA", "GNSS Fix"),
        ("NNR", "RTK fixed integer"),
        ("FP", "RTK float"),
    ] {
        assert_entries(&gns(modes), with_method(wants(GNS), Some(Code(word))));
    }
    // One system that is simulated, estimated, manual or undefined voids the position and the altitude.
    // An unknown letter beside a live one does not enter the word (SPEC-0053's rule for a GNS).
    for (modes, word) in [
        ("AS", "Simulator mode"),
        ("EN", "Estimated (DR) mode"),
        ("SA", "Simulator mode"),
        ("AE", "Estimated (DR) mode"),
        ("MA", "Manual input"),
        ("AX", "GNSS Fix"),
        ("NM", "Manual input"),
        ("ANNS", "Simulator mode"),
    ] {
        let wants = without_fix(wants(GNS));
        assert_entries(&gns(modes), with_method(wants, Some(Code(word))));
    }
    // No system says its data is good: the sentence is void, so every row is.
    for modes in ["NN", "NX"] {
        assert_entries(&gns(modes), all_no_data("GNS"));
    }
}

// Criterion 6, for each row of the table.
#[test]
fn an_absent_field_gives_no_entry() {
    for case in cases() {
        let mut others = wants_without(case.body, case.fields);
        if case.path == "navigation.magneticDeviation" {
            // The heading of a compass that sends no deviation is taken as it is (criterion 17).
            for (path, want) in &mut others {
                if *path == "navigation.headingMagnetic" {
                    *want = Num(98.3 * DEG);
                }
            }
        }
        // The quality of a GGA also says whether its position is live, and a GNS without modes is
        // void as a whole.
        if case.path == METHOD && case.body == GGA {
            others = without_fix(others);
        }
        if case.path == METHOD && case.body == GNS {
            others = all_no_data("GNS");
        }
        // A GSA without a fix mode has no fix (criterion 18).
        if case.path == DIMENSION {
            others = all_no_data("GSA");
        }
        assert_entries(&with_fields(case.body, case.fields, ""), others);
    }
}

// Criterion 7.
#[test]
fn the_wind_reference_picks_the_paths() {
    let mwv = |reference| with_fields(MWV_R, &[1], reference);
    let (angle, speed) = (Num(45.0 * DEG), Num(12.5 * KN));
    assert_entries(
        &mwv("R"),
        vec![
            ("environment.wind.angleApparent", angle),
            ("environment.wind.speedApparent", speed),
        ],
    );
    assert_entries(
        &mwv("T"),
        vec![
            ("environment.wind.angleTrueWater", angle),
            ("environment.wind.speedTrue", speed),
        ],
    );
    assert_entries(&mwv(""), vec![]);
}

// Criterion 8.
#[test]
fn the_source_and_the_key_of_an_entry() {
    for (connection, body, source) in [
        ("gps1", RMC, "nmea0183:gps1:GPRMC"),
        ("gps2", GNS, "nmea0183:gps2:GNGNS"),
        ("a:b", MDA, "nmea0183:a:b:WIMDA"),
    ] {
        let found = entries(&sentence(body), &Origin::new(connection));
        assert_eq!(found.len(), wants(body).len(), "{body}");
        for entry in found {
            assert_eq!(entry.source, SourceId::new(source));
            let path = entry.key.path.as_str();
            assert_eq!(entry.key, own(path), "the own vessel");
            assert!(wants(body).iter().any(|(expected, _)| *expected == path));
        }
    }
    for body in WITHOUT_ROWS {
        assert_eq!(entries_of(body), [], "{body}");
    }
}

// Criterion 13.
#[test]
fn a_gga_quality_that_is_not_live_gives_no_valid_position() {
    // The other rows are the same for every quality, except `methodQuality` (SPEC-0053).
    for (quality, method) in [
        ("1", Code("GNSS Fix")),
        ("2", Code("DGNSS fix")),
        ("4", Code("RTK fixed integer")),
        ("5", Code("RTK float")),
    ] {
        let wants = with_method(wants(GGA), Some(method));
        assert_entries(&with_fields(GGA, &[5], quality), wants);
    }
    for (quality, method) in [
        ("0", Some(Code("no GPS"))),
        ("6", Some(Code("Estimated (DR) mode"))),
        ("7", Some(Code("Manual input"))),
        ("8", Some(Code("Simulator mode"))),
        ("3", Some(Code("Precise GNSS"))),
        ("9", Some(NoData)),
        ("255", Some(NoData)),
        ("", None),
    ] {
        let wants = with_method(without_fix(wants(GGA)), method);
        assert_entries(&with_fields(GGA, &[5], quality), wants);
    }
}

// Criterion 15.
#[test]
fn a_wind_angle_has_one_range_whatever_the_sentence() {
    for (reference, relative, path) in [
        ("R", VWR, "environment.wind.angleApparent"),
        ("T", VWT, "environment.wind.angleTrueWater"),
    ] {
        let angle = |body: &str| {
            let found = entries_of(body);
            let entry = found.iter().find(|entry| entry.key == own(path));
            entry
                .unwrap_or_else(|| panic!("no angle: {body}"))
                .report
                .clone()
        };
        for (sent, expected) in [
            ("0.0", 0.0),
            ("90.0", 90.0),
            ("180.0", 180.0),
            ("180.5", -179.5),
            ("315.0", -45.0),
            ("359.0", -1.0),
        ] {
            let report = angle(&with_fields(
                &with_fields(MWV_R, &[1], reference),
                &[0],
                sent,
            ));
            assert!(agrees(&report, Num(expected * DEG)), "{sent}: {report:?}");
        }
        let port = with_fields(&with_fields(relative, &[0], "45.0"), &[1], "L");
        assert!(agrees(&angle(&port), Num(-45.0 * DEG)), "{port}");
    }
}

// Criterion 16. A receiver that lost its fix sends empty fields.
#[test]
fn an_empty_position_that_is_not_live_gives_no_valid_data() {
    for (body, position, mode, letter, word) in [
        (GGA, [1, 2, 3, 4], 5, "0", "no GPS"),
        (GGA, [1, 2, 3, 4], 5, "6", "Estimated (DR) mode"),
        (GLL, [0, 1, 2, 3], 6, "E", "Estimated (DR) mode"),
        (GNS, [1, 2, 3, 4], 5, "EN", "Estimated (DR) mode"),
    ] {
        let edited = with_fields(&with_fields(body, &position, ""), &[mode], letter);
        let wants = with_method(without_fix(wants(body)), Some(Code(word)));
        assert_entries(&edited, wants);
    }
}

// Criterion 17. The first field of an HDG is the compass reading, not yet the magnetic heading.
#[test]
fn an_hdg_heading_is_corrected_for_deviation() {
    for (fields, expected) in [
        ("98.3,10.0,E,12.6,W", 108.3),
        ("98.3,10.0,W,12.6,W", 88.3),
        ("98.3,,,12.6,W", 98.3),
        // Across north, both ways, and exactly north.
        ("355.0,10.0,E,,", 5.0),
        ("5.0,10.0,W,,", 355.0),
        ("350.0,10.0,E,,", 0.0),
    ] {
        let found = entries_of(&format!("HCHDG,{fields}"));
        let key = own("navigation.headingMagnetic");
        let entry = found.iter().find(|entry| entry.key == key);
        let report = entry.expect("a heading").report.clone();
        assert!(agrees(&report, Num(expected * DEG)), "{fields}: {report:?}");
    }
}

// Criterion 18.
#[test]
fn a_gsa_without_a_fix_gives_no_valid_dilution() {
    assert_entries(&with_fields(GSA, &[1], "3"), wants(GSA));
    let mut two = wants(GSA);
    for (path, want) in &mut two {
        if *path == DIMENSION {
            *want = Code("2D");
        }
    }
    assert_entries(&with_fields(GSA, &[1], "2"), two);
    for fix in ["1", ""] {
        assert_entries(&with_fields(GSA, &[1], fix), all_no_data("GSA"));
    }
}

// SPEC-0179, criterion 1.
#[test]
fn a_gsa_says_whether_the_fix_has_two_or_three_dimensions() {
    for (mode, word) in [("2", "2D"), ("3", "3D")] {
        let found = entries_of(&with_fields(GSA, &[1], mode));
        for (path, want) in [(DIMENSION, Code(word)), (VDOP, Num(1.7))] {
            let key = own(path);
            let entry = found.iter().find(|entry| entry.key == key);
            let report = entry.expect(path).report.clone();
            assert!(agrees(&report, want), "{mode}, {path}: {report:?}");
        }
    }
}

// Criterion 19. A void MWV speaks only of its own reference.
#[test]
fn a_void_wind_voids_only_its_reference() {
    for (body, paths) in [
        (
            MWV_R,
            [
                "environment.wind.angleApparent",
                "environment.wind.speedApparent",
            ],
        ),
        (
            MWV_T,
            [
                "environment.wind.angleTrueWater",
                "environment.wind.speedTrue",
            ],
        ),
    ] {
        let void = with_fields(body, &[4], "V");
        assert_entries(&void, paths.map(|path| (path, NoData)).to_vec());
    }
}

// Criterion 19, in the store: an instrument without boat speed sends a void true wind every time.
#[test]
fn a_void_true_wind_does_not_blink_the_apparent_wind() {
    let path = own("environment.wind.angleApparent");
    let void_true = with_fields(MWV_T, &[0, 2, 4], "");
    let void_true = with_fields(&void_true, &[4], "V");
    let mut rig = Rig::new(&["gps1"]);
    for millis in (0..5000).step_by(500) {
        rig.clock.set(Monotonic::from_millis(millis));
        rig.receive(
            "gps1",
            if millis % 1000 == 0 {
                MWV_R
            } else {
                &void_true
            },
        );
        let snapshot = rig.tick_at(millis);
        let now = Monotonic::from_millis(millis);
        assert!(snapshot.get(&path, now).is_some(), "at {millis} ms");
    }
    // A void apparent wind still fails it at once.
    rig.receive("gps1", &with_fields(MWV_R, &[4], "V"));
    let snapshot = rig.tick_at(5000);
    assert!(snapshot.get(&path, Monotonic::from_millis(5000)).is_none());
}

// Criterion 20.
#[test]
fn an_invalid_rudder_gives_no_valid_data() {
    for body in [
        with_fields(RSA, &[1], "V"),
        with_fields(RSA, &[1], ""),
        with_fields(with_fields(RSA, &[0], "").as_str(), &[1], "V"),
    ] {
        assert_entries(&body, all_no_data("RSA"));
    }
    // The other rudder's status is not this one's.
    assert_entries(&with_fields(RSA, &[3], "V"), wants(RSA));
    // No sensor at all is an absent field.
    assert_entries(&with_fields(RSA, &[0, 1], ""), vec![]);
}

// Criterion 11.
proptest! {
    #[test]
    fn no_sentence_makes_entries_panic(
        body in prop::sample::select(
            bodies().into_iter().chain(WITHOUT_ROWS).collect::<Vec<_>>()
        ),
        // One field in five is blanked: more would mostly give sentences that do not parse.
        blanked in prop::collection::vec(prop::bool::weighted(0.2), 24),
    ) {
        let has_rows = !WITHOUT_ROWS.contains(&body);
        prop_assert_eq!(!entries_of(body).is_empty(), has_rows, "{} as it is", body);

        let count = body.split(',').count() - 1;
        let fields: Vec<usize> = (0..count).filter(|&field| blanked[field]).collect();
        let edited = with_fields(body, &fields, "");
        // A value without its unit is an error of the parser, not a sentence.
        if let Ok(parsed) = parse(&format!("${edited}*{:02X}", checksum(&edited))) {
            for entry in entries(&parsed, &Origin::new("gps1")) {
                let path = entry.key.path.as_str();
                prop_assert!(
                    ROWS
                        .iter()
                        .any(|row| body.get(1..).is_some_and(|b| b.starts_with(row.sentence)
                            || b.get(1..).is_some_and(|b| b.starts_with(row.sentence)))
                            && row.path == path),
                    "{} gave {}, which is not in its rows", edited, path
                );
            }
        }
    }
}

// --- With the store -------------------------------------------------------------------------------

// Criterion 10. The timeouts are seen through a store: fresh at the timeout, stale just after it.
#[test]
fn the_store_config_has_the_timeouts_of_the_table() {
    let mut timeouts: BTreeMap<&str, u64> = cases()
        .iter()
        .map(|case| (case.path, case.timeout))
        .collect();
    assert_eq!(timeouts[POSITION], 5);
    assert_eq!(timeouts["environment.wind.angleApparent"], 2);
    assert_eq!(timeouts["environment.water.temperature"], 60);
    // A path with no row has the default of the store.
    timeouts.insert("environment.inside.temperature", 5);

    let mut rig = Rig::new(&["gps1"]);
    let source = SourceId::new("any");
    for path in timeouts.keys() {
        // A value of the type the path's contract takes.
        let value = match navcore::contract::of(path).expect("a contract") {
            Contract::Number(..) => Value::Number(1.0),
            Contract::Word(words) => Value::Code(words[0].into()),
            Contract::Position => Value::Position(Position::from_degrees(1.0, 2.0).expect("there")),
            Contract::Time => Value::Time(0),
        };
        let report = Report::good(value);
        rig.store
            .apply(Monotonic::ZERO, &own(path), &source, report);
    }
    let snapshot = rig.tick_at(0);
    for (path, seconds) in timeouts {
        let freshness = |millis| {
            let sources = snapshot.sources(&own(path), Monotonic::from_millis(millis));
            let reading = sources[0].reading.as_ref().expect("a reading");
            reading.freshness
        };
        assert_eq!(freshness(seconds * 1000), Freshness::Fresh, "{path}");
        assert_eq!(freshness(seconds * 1000 + 1), Freshness::Stale, "{path}");
    }
}

// Criterion 9.
#[test]
fn two_sentences_for_one_quantity_fail_over_in_the_store() {
    // 49 degrees 16.45 minutes north, 123 degrees 11.12 minutes west.
    let gll = "GPGLL,4916.450,N,12311.120,W,123519,A,A";
    let gll_fix = Pos(49.0 + 16.45 / 60.0, -(123.0 + 11.12 / 60.0));
    let mut rig = Rig::new(&["gps1"]);
    // Both every second; the RMC is silent after 3 s and back at 12 s. It is stale after 8 s, and has
    // been back for the failback time (5 s) at 17 s.
    for millis in (0..=20_000).step_by(100) {
        rig.clock.set(Monotonic::from_millis(millis));
        if millis % 1000 == 0 {
            rig.receive("gps1", gll);
            if millis <= 3000 || millis >= 12_000 {
                rig.receive("gps1", RMC);
            }
        }
        let snapshot = rig.tick_at(millis);
        let now = Monotonic::from_millis(millis);
        let (source, fix) = if millis <= 8000 || millis >= 17_000 {
            ("nmea0183:gps1:GPRMC", FIX)
        } else {
            ("nmea0183:gps1:GPGLL", gll_fix)
        };
        let reading = snapshot.get(&own(POSITION), now);
        let reading = reading.unwrap_or_else(|| panic!("no position at {millis} ms"));
        assert_eq!(reading.source, SourceId::new(source), "at {millis} ms");
        assert!(agrees(&Report::good(reading.value), fix), "at {millis} ms");
        assert_eq!(reading.freshness, Freshness::Fresh, "at {millis} ms");
        assert_eq!(snapshot.sources(&own(POSITION), now).len(), 2);
    }
}

// Criterion 14.
#[test]
fn any_talker_is_selected_by_the_rank_of_its_type() {
    let gprmc = RMC;
    let gnrmc = RMC.replacen("GP", "GN", 1);
    let iirmc = RMC.replacen("GP", "II", 1);
    let (gnrmc, iirmc) = (gnrmc.as_str(), iirmc.as_str());
    let source = |name: &str| Some(format!("nmea0183:{name}"));
    let both = ["gps1", "gps2"];

    // Any talker.
    assert_eq!(selected(&both, &[("gps1", gprmc)]), source("gps1:GPRMC"));
    assert_eq!(selected(&both, &[("gps1", gnrmc)]), source("gps1:GNRMC"));
    assert_eq!(selected(&both, &[("gps2", iirmc)]), source("gps2:IIRMC"));

    // The rank of the type, not the order of arrival, whoever the talker is.
    let arrivals = [("gps1", GLL), ("gps1", iirmc), ("gps1", GNS), ("gps1", GGA)];
    assert_eq!(selected(&both, &arrivals[..1]), source("gps1:GPGLL"));
    assert_eq!(selected(&both, &arrivals[..2]), source("gps1:IIRMC"));
    assert_eq!(selected(&both, &arrivals[..3]), source("gps1:GNGNS"));
    assert_eq!(selected(&both, &arrivals), source("gps1:GPGGA"));

    // Two talkers of one type: the first to arrive.
    let arrivals = [("gps1", gnrmc), ("gps1", gprmc)];
    assert_eq!(selected(&both, &arrivals), source("gps1:GNRMC"));
    let arrivals = [("gps1", gprmc), ("gps1", gnrmc)];
    assert_eq!(selected(&both, &arrivals), source("gps1:GPRMC"));

    // One rank on two connections: the connection given first, whatever arrives first.
    let arrivals = [("gps2", gprmc), ("gps1", gnrmc)];
    assert_eq!(selected(&both, &arrivals), source("gps1:GNRMC"));
    let reversed = ["gps2", "gps1"];
    assert_eq!(selected(&reversed, &arrivals), source("gps2:GPRMC"));

    // The rank comes before the connection: all of rank 1, then all of rank 2.
    let arrivals = [("gps1", GNS), ("gps1", gprmc), ("gps2", GGA)];
    assert_eq!(selected(&both, &arrivals), source("gps2:GPGGA"));

    // A connection that was not given is kept (`selected` checks it) and never selected.
    assert_eq!(selected(&["gps1"], &[("gps2", GGA)]), None);
    let arrivals = [("gps2", GGA), ("gps1", GLL)];
    assert_eq!(selected(&["gps1"], &arrivals), source("gps1:GPGLL"));

    // A name that starts another name, or has a `:`, is not mistaken for it.
    for (given, other) in [("gps", "gps1"), ("gps1", "gps"), ("a", "a:b"), ("a:b", "a")] {
        assert_eq!(selected(&[given], &[(other, GGA)]), None, "{given}");
        let arrivals = [(other, GGA), (given, GLL)];
        let expected = source(&format!("{given}:GPGLL"));
        assert_eq!(selected(&[given], &arrivals), expected);
        let arrivals = [(other, GGA), (given, GGA)];
        let expected = source(&format!("{given}:GPGGA"));
        assert_eq!(selected(&[given, other], &arrivals), expected);
    }
}

// --- Codes (SPEC-0053) ----------------------------------------------------------------------------

/// The words of the two paths in the Signal K schema (`gnss.methodQuality` and `gnss.integrity`).
const METHOD_WORDS: [&str; 9] = [
    "no GPS",
    "GNSS Fix",
    "DGNSS fix",
    "Precise GNSS",
    "RTK fixed integer",
    "RTK float",
    "Estimated (DR) mode",
    "Manual input",
    "Simulator mode",
];
const INTEGRITY_WORDS: [&str; 4] = ["Safe", "Caution", "Unsafe", "no Integrity checking"];

/// What a body says about a path, if anything.
fn report_of(body: &str, path: &str) -> Option<Report> {
    let found = entries_of(body);
    let key = own(path);
    found
        .into_iter()
        .find(|entry| entry.key == key)
        .map(|entry| entry.report)
}

fn code(word: &'static str) -> Option<Report> {
    Some(Report::good(Value::Code(word.into())))
}

// SPEC-0053, criterion 2.
#[test]
fn a_gga_quality_gives_its_method_word() {
    for (quality, word) in ["0", "1", "2", "3", "4", "5", "6", "7", "8"]
        .into_iter()
        .zip([
            "no GPS",
            "GNSS Fix",
            "DGNSS fix",
            "Precise GNSS",
            "RTK fixed integer",
            "RTK float",
            "Estimated (DR) mode",
            "Manual input",
            "Simulator mode",
        ])
    {
        let body = with_fields(GGA, &[5], quality);
        assert_eq!(report_of(&body, METHOD), code(word), "{body}");
    }
}

// SPEC-0053, criterion 3. An RMC keeps only the live modes (E, M and S void it), a GLL every mode
// but `N`, and a GNS every mode, though one that says only `N` is void.
#[test]
fn a_mode_letter_that_its_decoder_keeps_gives_its_method_word() {
    for (body, field, kept) in [
        (RMC, 11, "ADFPR"),
        (GLL, 6, "ADEFMPRS"),
        (GNS, 5, "ADEFMPRS"),
    ] {
        for letter in kept.chars().map(String::from) {
            let edited = with_fields(body, &[field], &letter);
            assert_eq!(
                report_of(&edited, METHOD),
                code(mode_word(&letter)),
                "{edited}"
            );
        }
    }
}

// SPEC-0053, criterion 3: every GNS of two or three systems. The word is that of the first letter of
// this order that any system has: simulator, manual, estimated, then the best live mode.
#[test]
fn a_gns_with_mixed_modes_gives_one_method_word() {
    const LETTERS: [char; 9] = ['A', 'D', 'E', 'F', 'M', 'N', 'P', 'R', 'S'];
    let check = |modes: String| {
        let order = ['S', 'M', 'E', 'R', 'F', 'P', 'D', 'A'];
        // Only `N`: the sentence is void.
        let expected = order
            .into_iter()
            .find(|&letter| modes.contains(letter))
            .map_or(Some(Report::NoValidData), |letter| {
                code(mode_word(&letter.to_string()))
            });
        let body = with_fields(GNS, &[5], &modes);
        assert_eq!(report_of(&body, METHOD), expected, "{modes}");
    };
    for a in LETTERS {
        for b in LETTERS {
            check(String::from_iter([a, b]));
            for c in LETTERS {
                check(String::from_iter([a, b, c]));
            }
        }
    }
    // The most systems the decoder takes, the deciding one last.
    check("AAAAAAAS".to_owned());
    check("NNNNNNNR".to_owned());
}

// SPEC-0053, criterion 4.
#[test]
fn a_navigational_status_gives_its_integrity_word() {
    for (body, field) in [(RMC, 12), (GNS, 12)] {
        for (status, word) in [
            ("S", "Safe"),
            ("C", "Caution"),
            ("U", "Unsafe"),
            ("V", "no Integrity checking"),
        ] {
            let edited = with_fields(body, &[field], status);
            assert_eq!(report_of(&edited, INTEGRITY), code(word), "{edited}");
        }
        assert_eq!(report_of(&with_fields(body, &[field], ""), INTEGRITY), None);
    }
}

// SPEC-0053, criteria 4 and 5: sentences of older devices, which end before the new fields, give
// their other rows and no entry for a field they do not have.
#[test]
fn a_sentence_without_the_mode_or_status_field_gives_no_entry_for_it() {
    for (full, fields) in [(RMC, 2), (GNS, 1), (GLL, 1)] {
        let mut parts: Vec<&str> = full.split(',').collect();
        parts.truncate(parts.len() - fields);
        let short = parts.join(",");
        let mut expected = wants(full);
        expected.retain(|(path, _)| *path != INTEGRITY && (*path != METHOD || full == GNS));
        assert_entries(&short, expected);
    }
}

// SPEC-0053, criterion 5.
#[test]
fn an_unknown_quality_or_mode_and_a_void_sentence_give_no_valid_codes() {
    let no_data = Some(Report::NoValidData);
    for quality in ["9", "10", "255"] {
        let body = with_fields(GGA, &[5], quality);
        assert_eq!(report_of(&body, METHOD), no_data, "{body}");
    }
    for (body, field) in [(RMC, 11), (GLL, 6), (GNS, 5)] {
        let edited = with_fields(body, &[field], "X");
        assert_eq!(report_of(&edited, METHOD), no_data, "{edited}");
    }
    for body in [
        with_fields(RMC, &[1], "V"),
        with_fields(GLL, &[5], "V"),
        with_fields(GNS, &[5], "NN"),
    ] {
        assert_eq!(report_of(&body, METHOD), no_data, "{body}");
    }
    // Void without a status in the sentence too: every row of its type.
    let void = with_fields(RMC, &[1, 11, 12], "");
    assert_eq!(report_of(&void, INTEGRITY), no_data, "{void}");
    assert_eq!(report_of(&void, METHOD), no_data, "{void}");
}

// SPEC-0053, criterion 6 (Decision 1).
#[test]
fn an_unsafe_or_caution_status_does_not_remove_the_position() {
    for body in [RMC, GNS] {
        for (status, word) in [("U", "Unsafe"), ("C", "Caution")] {
            let edited = with_fields(body, &[12], status);
            assert_eq!(report_of(&edited, INTEGRITY), code(word), "{edited}");
            let position = report_of(&edited, POSITION).expect("a position");
            assert!(agrees(&position, FIX), "{edited}: {position:?}");
        }
    }
}

// SPEC-0053, criteria 2 and 3: a code is a value in the store while the position of the same
// sentence is not live.
#[test]
fn a_simulated_fix_is_named_in_the_store_and_its_position_is_not_given() {
    for body in [with_fields(GGA, &[5], "8"), with_fields(GLL, &[6], "S")] {
        let mut rig = Rig::new(&["gps1"]);
        rig.receive("gps1", &body);
        let snapshot = rig.tick_at(0);
        let reading = snapshot.get(&own(METHOD), Monotonic::ZERO);
        let value = reading.map(|reading| reading.value);
        assert_eq!(value, Some(Value::Code("Simulator mode".into())), "{body}");
        assert_eq!(
            snapshot.get(&own(POSITION), Monotonic::ZERO),
            None,
            "{body}"
        );
    }
}

// SPEC-0053, criterion 7: whatever a sentence says in its quality, mode and status fields, a code is
// a word of its path's list.
proptest! {
    #[test]
    fn every_code_is_in_the_signal_k_list_of_its_path(
        quality in "|[0-9]{1,3}",
        mode in "|[A-Z]{1,9}",
        status in "|[SCUVX]",
        valid in "[AV]",
    ) {
        for body in [
            with_fields(GGA, &[5], &quality),
            with_fields(&with_fields(RMC, &[11], &mode), &[12], &status),
            with_fields(&with_fields(GNS, &[5], &mode), &[12], &status),
            with_fields(&with_fields(GLL, &[6], &mode), &[5], &valid),
        ] {
            let Ok(parsed) = parse(&format!("${body}*{:02X}", checksum(&body))) else {
                continue;
            };
            for entry in entries(&parsed, &Origin::new("gps1")) {
                let path = entry.key.path.as_str();
                let words: &[&str] = match path {
                    METHOD => &METHOD_WORDS,
                    INTEGRITY => &INTEGRITY_WORDS,
                    _ => &[],
                };
                if let Report::Value { value, .. } = entry.report {
                    match value {
                        Value::Code(word) => prop_assert!(words.contains(&&*word), "{}: {}", body, word),
                        _ => prop_assert!(words.is_empty(), "{}: {} is not a code", body, path),
                    }
                }
            }
        }
    }
}

// SPEC-0053, criterion 7: every row that gives a code, with every input that it knows.
#[test]
fn the_code_rows_give_all_the_words_of_their_lists_and_no_other() {
    let mut bodies = Vec::new();
    for quality in 0..=9 {
        bodies.push(with_fields(GGA, &[5], &quality.to_string()));
    }
    for letter in ('A'..='Z').map(String::from) {
        bodies.push(with_fields(RMC, &[11], &letter));
        bodies.push(with_fields(GNS, &[5], &letter));
        bodies.push(with_fields(GLL, &[6], &letter));
    }
    for status in ["S", "C", "U", "V"] {
        bodies.push(with_fields(RMC, &[12], status));
        bodies.push(with_fields(GNS, &[12], status));
    }
    for mode in 1..=3 {
        bodies.push(with_fields(GSA, &[1], &mode.to_string()));
    }
    let mut seen: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for body in &bodies {
        let codes = [METHOD, INTEGRITY, DIMENSION];
        for (path, key) in codes.map(|path| (path, own(path))) {
            for entry in entries_of(body)
                .into_iter()
                .filter(|entry| entry.key == key)
            {
                if let Report::Value {
                    value: Value::Code(word),
                    ..
                } = entry.report
                {
                    seen.entry(path).or_default().insert(word.into_owned());
                }
            }
        }
    }
    let words = |all: &[&str]| all.iter().map(|word| (*word).to_owned()).collect();
    assert_eq!(seen.get(METHOD), Some(&words(&METHOD_WORDS)));
    assert_eq!(seen.get(INTEGRITY), Some(&words(&INTEGRITY_WORDS)));
    assert_eq!(seen.get(DIMENSION), Some(&words(&["2D", "3D"])));
}

// --- The figures of the fix follow the position (SPEC-0063) -----------------------------------------

const SATELLITES: &str = "navigation.gnss.satellites";
const HDOP: &str = "navigation.gnss.horizontalDilution";
const SEPARATION: &str = "navigation.gnss.geoidalSeparation";

/// The paths that say something about one fix, as the spec lists them.
const OF_THE_FIX: [&str; 12] = [
    METHOD,
    INTEGRITY,
    SATELLITES,
    HDOP,
    "navigation.gnss.positionDilution",
    ALTITUDE,
    SEPARATION,
    "navigation.gnss.differentialAge",
    "navigation.gnss.differentialReference",
    VDOP,
    DIMENSION,
    "navigation.gnss.positionError",
];

/// A receiver with a fix sends these every second; together they fill the position and all twelve.
const WITH_FIX: [&str; 5] = [GGA, GNS, GSA, GST, RMC];

/// What a receiver sends without a fix: a GGA of quality 0, and the others void.
fn no_fix() -> Vec<String> {
    vec![
        with_fields(GGA, &[5], "0"),
        with_fields(GNS, &[5], "NN"),
        with_fields(GSA, &[1], "1"),
        with_fields(RMC, &[1], "V"),
    ]
}

/// The connection that the value of a path comes from.
fn connection(snapshot: &Snapshot, path: &str) -> Option<String> {
    let source = snapshot.selected(&own(path))?;
    source.as_str().split(':').nth(1).map(str::to_owned)
}

fn word(snapshot: &Snapshot, now: u64) -> Option<Value> {
    let reading = snapshot.get(&own(METHOD), Monotonic::from_millis(now))?;
    Some(reading.value)
}

/// `gps1` and `gps2`, both with a fix, at 0 s.
fn two_receivers() -> Rig {
    let mut rig = Rig::new(&["gps1", "gps2"]);
    for body in WITH_FIX {
        rig.receive("gps1", body);
        rig.receive("gps2", body);
    }
    let snapshot = rig.tick_at(0);
    for path in OF_THE_FIX.into_iter().chain([POSITION]) {
        let from = connection(&snapshot, path);
        assert_eq!(from.as_deref(), Some("gps1"), "{path}");
    }
    rig
}

// Criterion 1.
#[test]
fn following_1_all_come_from_the_first_receiver() {
    two_receivers();
}

// Criteria 2 and 3.
#[test]
fn following_2_and_3_the_figures_move_and_return_with_the_position() {
    let mut rig = two_receivers();
    // gps1 has no fix from 1 s to 4 s and is good again from 5 s: the position returns at 10 s.
    for millis in (100..=12_000).step_by(100) {
        rig.clock.set(Monotonic::from_millis(millis));
        if millis % 1000 == 0 {
            for body in WITH_FIX {
                rig.receive("gps2", body);
            }
            if (1000..5000).contains(&millis) {
                for body in no_fix() {
                    rig.receive("gps1", &body);
                }
            } else {
                for body in WITH_FIX {
                    rig.receive("gps1", body);
                }
            }
        }
        let snapshot = rig.tick_at(millis);
        let expected = if (1000..10_000).contains(&millis) {
            "gps2"
        } else {
            "gps1"
        };
        for path in OF_THE_FIX.into_iter().chain([POSITION]) {
            let from = connection(&snapshot, path);
            assert_eq!(from.as_deref(), Some(expected), "{path} at {millis} ms");
        }
        assert_eq!(
            word(&snapshot, millis),
            Some(Value::Code("GNSS Fix".into())),
            "at {millis} ms"
        );
    }
}

// Criterion 4.
#[test]
fn following_4_a_figure_that_the_receiver_does_not_send_has_no_value() {
    let mut rig = Rig::new(&["gps1", "gps2"]);
    for body in no_fix() {
        rig.receive("gps1", &body);
    }
    rig.receive("gps2", &with_fields(GGA, &[7], ""));
    let snapshot = rig.tick_at(0);
    assert_eq!(connection(&snapshot, POSITION).as_deref(), Some("gps2"));
    assert_eq!(connection(&snapshot, SATELLITES).as_deref(), Some("gps2"));
    assert_eq!(snapshot.get(&own(HDOP), Monotonic::ZERO), None);
    let listed = snapshot.sources(&own(HDOP), Monotonic::ZERO);
    let gga = listed
        .iter()
        .find(|s| s.source.as_str() == "nmea0183:gps1:GPGGA")
        .expect("the reading of gps1");
    assert!(gga.reading.is_some() && !gga.selected);
}

// Criterion 5.
#[test]
fn following_5_the_figures_of_a_silent_sentence_go_by_their_own_timeouts() {
    let mut rig = Rig::new(&["gps1", "gps2"]);
    for millis in (0..=12_000).step_by(100) {
        rig.clock.set(Monotonic::from_millis(millis));
        if millis % 1000 == 0 {
            rig.receive("gps1", RMC);
        }
        if millis == 0 {
            rig.receive("gps1", GGA);
            rig.receive("gps1", GNS);
        }
        let snapshot = rig.tick_at(millis);
        let selected = |path| {
            let source = snapshot.selected(&own(path));
            source.map(|source| source.as_str().to_owned())
        };
        let kind = if millis <= 5000 { "GPGGA" } else { "GPRMC" };
        for path in [POSITION, METHOD] {
            let expected = format!("nmea0183:gps1:{kind}");
            assert_eq!(selected(path), Some(expected), "{path} at {millis} ms");
        }
        for path in [SATELLITES, HDOP, ALTITUDE, SEPARATION] {
            let expected = (millis <= 10_000).then(|| "nmea0183:gps1:GPGGA".to_owned());
            assert_eq!(selected(path), expected, "{path} at {millis} ms");
        }
    }
}

// Criterion 6.
#[test]
fn following_6_without_a_position_the_word_says_why() {
    let mut rig = Rig::new(&["gps1", "gps2"]);
    for body in no_fix() {
        rig.receive("gps1", &body);
        rig.receive("gps2", &body);
    }
    let snapshot = rig.tick_at(0);
    assert_eq!(snapshot.get(&own(POSITION), Monotonic::ZERO), None);
    assert_eq!(word(&snapshot, 0), Some(Value::Code("no GPS".into())));
    assert_eq!(connection(&snapshot, METHOD).as_deref(), Some("gps1"));
}

// Criterion 13.
#[test]
fn every_gnss_path_follows() {
    let of_the_table: BTreeSet<&str> = ROWS
        .iter()
        .map(|row| row.path)
        .filter(|path| path.starts_with("navigation.gnss."))
        .collect();
    assert_eq!(of_the_table, BTreeSet::from(OF_THE_FIX));
    assert_eq!(of_the_table, BTreeSet::from(FOLLOW_THE_POSITION));
    // The store applies it to each: a value of gps1 is not used beside the position of gps2.
    for path in FOLLOW_THE_POSITION {
        let mut rig = Rig::new(&["gps1", "gps2"]);
        rig.receive("gps2", GGA);
        for row in ROWS.iter().filter(|row| row.path == path) {
            let source = SourceId::new(&format!("nmea0183:gps1:GP{}", row.sentence));
            let report = Report::good(Value::Number(1.0));
            rig.store
                .apply(Monotonic::ZERO, &own(path), &source, report);
        }
        let snapshot = rig.tick_at(0);
        assert_eq!(connection(&snapshot, POSITION).as_deref(), Some("gps2"));
        let from = connection(&snapshot, path);
        assert_ne!(from.as_deref(), Some("gps1"), "{path}");
    }
}

// Criterion 14: with no connections named there are no devices, so nothing can follow.
#[test]
fn without_origins_nothing_follows() {
    let mut rig = Rig::new(&[]);
    rig.receive("gps1", GGA);
    rig.receive("gps1", RMC);
    let snapshot = rig.tick_at(0);
    for path in [POSITION, METHOD, INTEGRITY, SATELLITES] {
        let from = connection(&snapshot, path);
        assert_eq!(from.as_deref(), Some("gps1"), "{path}");
    }
}

// --- The remaining fields (SPEC-0068) ---------------------------------------------------------------

const DATETIME: &str = "navigation.datetime";

// Criterion 2.
#[test]
fn a_date_and_a_time_give_milliseconds_since_1970() {
    let zda = |time: &str, day: &str, month: &str, year: &str| {
        format!("GPZDA,{time},{day},{month},{year},00,00")
    };
    let cases = [
        (zda("235959.25", "29", "02", "2024"), 1_709_251_199_250),
        (zda("000000", "01", "03", "2024"), 1_709_251_200_000),
        (zda("000000.00", "01", "01", "2000"), 946_684_800_000),
        // What is less than a millisecond is dropped, and a decimal fraction is not cut short.
        (zda("000000.2909", "01", "01", "2000"), 946_684_800_290),
        (zda("000000.29", "01", "01", "2000"), 946_684_800_290),
    ];
    for (body, expected) in cases {
        assert_entries(&body, vec![(DATETIME, Time(expected))]);
    }
    let rmc = with_fields(&with_fields(RMC, &[0], "235959.25"), &[8], "290224");
    assert_eq!(
        report_of(&rmc, DATETIME),
        Some(Report::good(Value::Time(1_709_251_199_250)))
    );
    for body in [
        zda("", "29", "02", "2024"),
        zda("235959", "", "", ""),
        with_fields(RMC, &[0], ""),
        with_fields(RMC, &[8], ""),
    ] {
        assert_eq!(report_of(&body, DATETIME), None, "{body}");
    }
}

// Criterion 3.
#[test]
fn the_offset_of_a_dpt_is_to_the_surface_or_to_the_keel() {
    const TRANSDUCER: &str = "environment.depth.belowTransducer";
    const SURFACE: &str = "environment.depth.belowSurface";
    const KEEL: &str = "environment.depth.belowKeel";
    const TO_SURFACE: &str = "environment.depth.surfaceToTransducer";
    const TO_KEEL: &str = "environment.depth.transducerToKeel";
    let depth = (TRANSDUCER, Num(5.0));
    let cases = [
        (
            "5.0,0.5",
            vec![depth, (SURFACE, Num(5.5)), (TO_SURFACE, Num(0.5))],
        ),
        (
            "5.0,-1.5",
            vec![depth, (KEEL, Num(3.5)), (TO_KEEL, Num(1.5))],
        ),
        (
            "5.0,-6.0",
            vec![depth, (KEEL, Num(-1.0)), (TO_KEEL, Num(6.0))],
        ),
        ("5.0,0.0", vec![depth]),
        ("5.0,", vec![depth]),
        (",0.5", vec![(TO_SURFACE, Num(0.5))]),
        (",-1.5", vec![(TO_KEEL, Num(1.5))]),
    ];
    for (fields, expected) in cases {
        assert_entries(&format!("SDDPT,{fields}"), expected);
    }
}

// Criterion 5.
#[test]
fn an_xdr_gives_the_first_group_of_each_role() {
    assert_entries(
        "IIXDR,A,4.0,D,ROLL,C,30.0,C,CABIN,A,2.0,D,PITCH,P,1.0,B,BARO",
        vec![
            ("navigation.attitude.roll", Num(4.0 * DEG)),
            ("navigation.attitude.pitch", Num(2.0 * DEG)),
            ("environment.outside.pressure", Num(100_000.0)),
        ],
    );
    assert_entries(
        "IIXDR,A,4.0,D,ROLL,A,5.0,D,ROLL",
        vec![("navigation.attitude.roll", Num(4.0 * DEG))],
    );
    // A group that measures nothing is passed over; a name in place of the unit is no roll.
    assert_entries(
        "IIXDR,A,,D,ROLL,A,5.0,D,ROLL",
        vec![("navigation.attitude.roll", Num(5.0 * DEG))],
    );
    assert_entries("IIXDR,A,5.0,,ROLL", vec![]);
}

// Criterion 6.
#[test]
fn an_rpm_is_of_the_engine_or_the_shaft_that_it_names() {
    for body in [
        "IIRPM,E,5,1800.0,,A",
        "IIRPM,E,,1800.0,,A",
        "IIRPM,,1,1800.0,,A",
        "IIRPM,E,1,,,A",
    ] {
        assert_entries(body, vec![]);
    }
    assert_entries(
        "IIRPM,S,2,740.0,50.0,V",
        vec![("propulsion.shaft2.revolutions", NoData)],
    );
    assert_entries(
        "IIRPM,E,1,,,V",
        vec![("propulsion.engine1.revolutions", NoData)],
    );
    for body in [
        "IIRPM,E,5,,,V",
        "IIRPM,,1,,,V",
        "IIRPM,E,,,,V",
        "IIRPM,X,1,,,V",
    ] {
        assert_entries(body, vec![]);
    }
}

// Criterion 7.
#[test]
fn a_differential_station_counts_only_with_an_age() {
    const AGE: &str = "navigation.gnss.differentialAge";
    const STATION: &str = "navigation.gnss.differentialReference";
    for (body, age, station) in [(GGA, 12, 13), (GNS, 10, 11)] {
        let without_age = with_fields(&with_fields(body, &[age], ""), &[station], "0000");
        assert_eq!(report_of(&without_age, STATION), None, "{body}");
        let zero = with_fields(body, &[station], "0000");
        assert_eq!(
            report_of(&zero, STATION),
            Some(Report::good(Value::Number(0.0)))
        );
    }
    let bad = with_fields(&with_fields(GGA, &[12], "x"), &[13], "99999");
    assert_eq!(report_of(&bad, AGE), None);
    assert_eq!(report_of(&bad, STATION), None);
    assert!(report_of(&bad, POSITION).is_some());
}

/// Whether a sentence has rows. There is no `_`: a new sentence type does not compile until somebody
/// says it here, and in the table or in "Not stored" of SPEC-0068.
fn is_mapped(sentence: &Sentence) -> bool {
    match sentence {
        Sentence::Rmc(_)
        | Sentence::Gga(_)
        | Sentence::Vtg(_)
        | Sentence::Hdt(_)
        | Sentence::Dpt(_)
        | Sentence::Dbt(_)
        | Sentence::Gll(_)
        | Sentence::Gns(_)
        | Sentence::Zda(_)
        | Sentence::Hdg(_)
        | Sentence::Hdm(_)
        | Sentence::Ths(_)
        | Sentence::Mwv(_)
        | Sentence::Mwd(_)
        | Sentence::Vwr(_)
        | Sentence::Mtw(_)
        | Sentence::Vhw(_)
        | Sentence::Rot(_)
        | Sentence::Rsa(_)
        | Sentence::Rpm(_)
        | Sentence::Vlw(_)
        | Sentence::Dbk(_)
        | Sentence::Dbs(_)
        | Sentence::Gsa(_)
        | Sentence::Mda(_)
        | Sentence::Mta(_)
        | Sentence::Vwt(_)
        | Sentence::Vdr(_)
        | Sentence::SeaTalk(_)
        | Sentence::Xdr(_)
        | Sentence::Gst(_)
        | Sentence::Pgrme(_)
        | Sentence::Vbw(_)
        | Sentence::Phtro(_)
        | Sentence::Psxn23(_)
        | Sentence::Prdid(_)
        | Sentence::Pfecatt(_)
        | Sentence::Pskpdpt(_)
        | Sentence::Pnkep01(_)
        | Sentence::Pnkep02(_)
        | Sentence::Pnkep03(_)
        | Sentence::Vpw(_) => true,
        // Residuals of the fix (#255), satellites and texts, which fill no path.
        Sentence::Gbs(_)
        | Sentence::Grs(_)
        | Sentence::Gsv(_)
        | Sentence::Txt(_)
        | Sentence::Pgrmz(_)
        | Sentence::Pashr(_)
        | Sentence::Pgrmm(_)
        | Sentence::Psxn20(_)
        | Sentence::Ptnlavr(_)
        | Sentence::Pfechve(_)
        | Sentence::Osd(_)
        // Datum, dual speeds and radar targets fill nothing yet (#444, #445).
        | Sentence::Dtm(_)
        | Sentence::Ttm(_)
        | Sentence::Tll(_)
        | Sentence::Alf(_)
        | Sentence::Alc(_)
        | Sentence::Arc(_)
        | Sentence::Acn(_)
        | Sentence::Ala(_)
        | Sentence::Hsc(_)
        | Sentence::Rsd(_)
        | Sentence::Msk(_)
        | Sentence::Mss(_)
        | Sentence::Alm(_)
        | Sentence::Stn(_)
        | Sentence::Fsi(_)
        | Sentence::Sfi(_)
        | Sentence::Apa(_)
        | Sentence::Bec(_)
        | Sentence::Xtr(_)
        | Sentence::Zfo(_)
        | Sentence::Gtd(_)
        | Sentence::Rma(_)
        | Sentence::Trf(_)
        | Sentence::Glc(_)
        | Sentence::Lcd(_)
        | Sentence::Oln(_)
        | Sentence::Dcn(_)
        | Sentence::Gxa(_)
        | Sentence::Hfb(_)
        | Sentence::Its(_)
        | Sentence::Tds(_)
        | Sentence::Tfi(_)
        | Sentence::Tpc(_)
        | Sentence::Tpr(_)
        | Sentence::Tpt(_)
        | Sentence::Tlb(_) => false,
        // Waypoints, legs and routes: SPEC-0069.
        Sentence::Apb(_)
        | Sentence::Bod(_)
        | Sentence::Bwc(_)
        | Sentence::Bwr(_)
        | Sentence::Rmb(_)
        | Sentence::Wpl(_)
        | Sentence::Xte(_)
        | Sentence::Wcv(_)
        | Sentence::Ztg(_)
        | Sentence::Aam(_)
        | Sentence::Bww(_)
        | Sentence::Wnc(_)
        | Sentence::Wdc(_)
        | Sentence::Wdr(_)
        | Sentence::Wfm(_)
        | Sentence::Rte(_)
        | Sentence::R00(_) => false,
        // Alarms, distress calls and AIS (SPEC-0066).
        Sentence::Alr(_)
        | Sentence::Ack(_)
        | Sentence::Dsc(_)
        | Sentence::Dse(_)
        | Sentence::Vdm(_) => false,
        Sentence::Unsupported(_) => false,
    }
}

// Criterion 9.
#[test]
fn every_sentence_is_mapped_or_listed() {
    for body in bodies() {
        assert!(is_mapped(&sentence(body)), "{body}");
    }
    for body in WITHOUT_ROWS {
        let parsed = sentence(body);
        let has_rows = ROWS
            .iter()
            .any(|row| row.sentence == parsed.sentence_type());
        assert_eq!(is_mapped(&parsed), has_rows, "{body}");
    }
}

// SPEC-0148 criterion 8: where the computed variation stands among the sources.
#[test]
fn the_computed_variation_is_ranked_by_the_setting_and_only_among_instruments() {
    let selected = |origins: &[&str], model_first| {
        let origins: Vec<Origin> = origins.iter().map(|name| Origin::new(name)).collect();
        let mut store = Store::new(store_config_ranked(&origins, &[], model_first));
        let key = own("navigation.magneticVariation");
        let now = Monotonic::ZERO;
        let body = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W,A,S";
        for entry in entries(&sentence(body), &Origin::new("gps")) {
            store.apply(now, &entry.key, &entry.source, entry.report);
        }
        let computed = navcore::store::Report::good(engine_api::Value::Number(0.1));
        store.apply(
            now,
            &key,
            &engine_api::SourceId::new(variation::SOURCE),
            computed,
        );
        store.tick(now);
        let source = store.cell().load().selected(&key).cloned();
        source.map(|source| source.as_str().to_owned())
    };
    let model = Some(variation::SOURCE.to_owned());
    let instrument = Some("nmea0183:gps:GPRMC".to_owned());
    assert_eq!(selected(&["gps"], true), model);
    assert_eq!(selected(&["gps"], false), instrument);
    // With no connections there is no list, which would shut the instruments out.
    assert_eq!(selected(&[], true), instrument);
}
