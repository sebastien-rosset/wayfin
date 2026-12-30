//! NMEA 0183 sentences to typed measurements.
//!
//! Specs: `specs/0005-nmea0183-sentences.md`, `specs/0007-nmea0183-group-1.md`,
//! `specs/0008-nmea0183-rmc-vtg-mode.md`, `specs/0009-nmea0183-wind-water.md`,
//! `specs/0010-nmea0183-motion-depth.md`, `specs/0011-nmea0183-gnss-quality-osd.md` and
//! `specs/0012-nmea0183-meteo-wind.md`, `specs/0013-nmea0183-navigation.md` and
//! `specs/0015-nmea0183-waypoint-leg-and-current.md` and `specs/0016-nmea0183-gsv-and-routes.md` and
//! `specs/0118-nmea0183-datum-speed-targets.md` and
//! `specs/0119-nmea0183-alert-sentences.md`.
//! SPEC-0120: `specs/0120-nmea0183-steering-and-radar-data.md`.
//! SPEC-0121: `specs/0121-nmea0183-beacon-almanac-radio.md`.
//! SPEC-0122: `specs/0122-nmea0183-older-navigation.md`.
//! SPEC-0123: `specs/0123-nmea0183-trawl-sentences.md`.
//! SPEC-0124: `specs/0124-nmea0183-loran-omega-decca-transit.md`.
//! SPEC-0125: `specs/0125-nmea0183-vendor-sentences.md`.
//! [`parse`] applies the SPEC-0002 framing and checksum check, looks the sentence type up in
//! [`SUPPORTED`] and decodes its fields. Adding a sentence is one table entry, a decoder built from
//! the shared field decoders below, and its tests.
//!
//! Nothing here panics on any input: every slice and index is checked, and there is no `unwrap`.

use geodesy::{Angle, Position};

use super::dsc::{DataSet, Dsc, Dse, EndOfSequence};

use super::{MAX_SENTENCE_LEN, SentenceError};

mod alert;
pub use alert::*;
use alert::{decode_acn, decode_ala, decode_alc, decode_alf, decode_arc};

mod steering;
pub use steering::*;
use steering::{decode_hsc, decode_rsd, decode_vpw};

mod radio;
pub use radio::*;
use radio::{decode_alm, decode_fsi, decode_msk, decode_mss, decode_sfi, decode_stn};

mod older;
pub use older::*;
use older::{decode_apa, decode_bec, decode_gtd, decode_rma, decode_trf, decode_xtr, decode_zfo};

mod trawl;
pub use trawl::*;
use trawl::{decode_hfb, decode_its, decode_tds, decode_tfi, decode_tpc, decode_tpr, decode_tpt};

mod loran;
pub use loran::*;
use loran::{decode_dcn, decode_glc, decode_gxa, decode_lcd, decode_oln};

mod seatalk;
pub use seatalk::*;

mod vendor;
pub use vendor::*;
use vendor::{
    decode_pfecatt, decode_pfechve, decode_pgrmm, decode_phtro, decode_pnkep01, decode_pnkep02,
    decode_pnkep03, decode_prdid, decode_pskpdpt, decode_psxn20, decode_psxn23, decode_ptnlavr,
};

/// A two-letter talker identifier (`GP`, `GN`, `HE`, `II`, `SD`...), upper-case ASCII.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Talker([u8; 2]);

impl Talker {
    /// A talker from exactly two upper-case letters or digits, else `None`.
    fn from_text(text: &str) -> Option<Self> {
        let &[first, second] = text.as_bytes() else {
            return None;
        };
        let valid = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit();
        (valid(first) && valid(second)).then_some(Self([first, second]))
    }

    /// The identifier as text, for example `"GP"`.
    pub fn as_str(&self) -> &str {
        // The bytes are checked to be ASCII letters or digits before a `Talker` is made.
        std::str::from_utf8(&self.0).unwrap_or("")
    }

    /// A talker from exactly two upper-case letters or digits, else `None`.
    pub fn new(text: &str) -> Option<Self> {
        Self::from_text(text)
    }

    /// `EC`: an electronic chart system, what a plotter is (SPEC-0022, Decision 9).
    pub const ECDIS: Talker = Talker(*b"EC");
}

/// UTC time of day as sent in a sentence. Data only, never used for freshness (SPEC-0005 scope).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UtcTime {
    /// Hour, 0 to 23.
    pub hour: u8,
    /// Minute, 0 to 59.
    pub minute: u8,
    /// Seconds with any fraction, from 0 up to but not including 60.
    pub second: f64,
}

/// A calendar date from an RMC sentence, with the two-digit year already expanded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    /// Year, 1980 to 2079.
    pub year: u16,
    /// Month, 1 to 12.
    pub month: u8,
    /// Day of the month, 1 to 31 and valid for the month.
    pub day: u8,
}

/// A sentence that is either void (the sender says its data is not valid) or carries values.
///
/// A void sentence carries no position, speed or course, whatever its fields contain.
#[derive(Debug, Clone, PartialEq)]
pub enum Validity<T> {
    /// The sender marked the data not valid: RMC status `V`, or an RMC or VTG mode that is not a live
    /// fix (SPEC-0008); an MWV, ROT or RPM status that is not `A` (SPEC-0009, SPEC-0010); GLL, GNS
    /// and THS have their own rules (SPEC-0007).
    Void,
    /// The data is valid; individual fields may still be absent.
    Valid(T),
}

/// The values of a valid RMC. Absent fields are `None`, never zero.
#[derive(Debug, Clone, PartialEq)]
pub struct RmcData {
    /// Position, or `None` if any of its four fields is empty.
    pub position: Option<Position>,
    /// Speed over ground in metres per second.
    pub speed_over_ground: Option<f64>,
    /// Course over ground, true, clockwise from north.
    pub course_over_ground: Option<Angle>,
    /// Magnetic variation, east positive (so 3.1° west is −3.1°).
    pub magnetic_variation: Option<Angle>,
    /// Positioning mode (NMEA 2.3 and later); absent when the sentence has none.
    pub mode: Option<PositionMode>,
    /// Navigation status (NMEA 4.1), if the sentence has the field and it is filled.
    ///
    /// **A valid RMC may carry `Caution`, `Unsafe` or `NotValid`.** `Validity::Valid` says the
    /// receiver has a live fix, not that the position is safe to navigate by; whoever uses this
    /// value must look at the status (what the store does with it is decided in #69).
    pub navigation_status: Option<NavigationStatus>,
}

/// Recommended minimum navigation data.
#[derive(Debug, Clone, PartialEq)]
pub struct Rmc {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time, if present.
    pub time: Option<UtcTime>,
    /// Date, if present.
    pub date: Option<Date>,
    /// Void, or the values.
    pub status: Validity<RmcData>,
}

/// GGA fix quality indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixQuality {
    /// 0: no fix.
    NoFix,
    /// 1: GPS.
    Gps,
    /// 2: differential GPS.
    Differential,
    /// 4: RTK fixed.
    RtkFixed,
    /// 5: RTK float.
    RtkFloat,
    /// 6: estimated (dead reckoning).
    Estimated,
    /// 7: manual input.
    Manual,
    /// 8: simulation.
    Simulation,
    /// Any other value, kept as sent.
    Other(u8),
}

/// GPS fix data.
#[derive(Debug, Clone, PartialEq)]
pub struct Gga {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time, if present.
    pub time: Option<UtcTime>,
    /// Position; always `None` when the quality is [`FixQuality::NoFix`].
    pub position: Option<Position>,
    /// Fix quality, if present.
    pub quality: Option<FixQuality>,
    /// Satellites in use.
    pub satellites: Option<u8>,
    /// Horizontal dilution of precision.
    pub hdop: Option<f64>,
    /// Antenna altitude above mean sea level, metres.
    pub altitude: Option<f64>,
    /// Geoid separation, metres.
    pub geoid_separation: Option<f64>,
    /// Age of the differential corrections in seconds; absent if it cannot be read.
    pub differential_age: Option<f64>,
    /// Differential reference station, 0 to 4095, as sent; absent if it cannot be read. Receivers
    /// without corrections send 0 with no age.
    pub differential_station: Option<u16>,
}

/// The values of a valid VTG. Absent fields are `None`, never zero.
#[derive(Debug, Clone, PartialEq)]
pub struct VtgData {
    /// Course over ground, true.
    pub course_true: Option<Angle>,
    /// Course over ground, magnetic.
    pub course_magnetic: Option<Angle>,
    /// Speed over ground in metres per second.
    pub speed_over_ground: Option<f64>,
    /// Positioning mode (NMEA 2.3 and later); absent when the sentence has none.
    pub mode: Option<PositionMode>,
}

/// Course and speed over ground.
#[derive(Debug, Clone, PartialEq)]
pub struct Vtg {
    /// Who sent it.
    pub talker: Talker,
    /// Void (the mode says the data is not a live fix, SPEC-0008), or the values.
    pub status: Validity<VtgData>,
}

/// Heading, true.
#[derive(Debug, Clone, PartialEq)]
pub struct Hdt {
    /// Who sent it.
    pub talker: Talker,
    /// Heading in [0, 2π) rad.
    pub heading: Option<Angle>,
}

/// Depth with the transducer offset.
#[derive(Debug, Clone, PartialEq)]
pub struct Dpt {
    /// Who sent it.
    pub talker: Talker,
    /// Depth below the transducer, metres.
    pub depth: Option<f64>,
    /// Transducer offset, metres, as sent: positive to the waterline, negative to the keel.
    pub offset: Option<f64>,
}

/// Depth below the transducer.
#[derive(Debug, Clone, PartialEq)]
pub struct Dbt {
    /// Who sent it.
    pub talker: Talker,
    /// Depth below the transducer, metres: from the metres field, else feet, else fathoms.
    pub depth: Option<f64>,
}

/// What a position sender says about where its position came from (GLL, GNS mode indicator).
///
/// `NotValid` and `Other` never appear in a valid GLL, which is void instead; in a GNS they say
/// what one constellation reported (SPEC-0007, mode indicators).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PositionMode {
    /// `A`: autonomous.
    Autonomous,
    /// `D`: differential.
    Differential,
    /// `E`: estimated (dead reckoning).
    Estimated,
    /// `F`: RTK float.
    RtkFloat,
    /// `M`: manual input.
    Manual,
    /// `P`: precise.
    Precise,
    /// `R`: RTK integer.
    RtkInteger,
    /// `S`: simulator.
    Simulator,
    /// `N`: data not valid.
    NotValid,
    /// Any other upper-case letter, kept as sent.
    Other(char),
}

/// What a heading sender says about its heading (THS mode indicator). `V` (not valid) is void.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum HeadingMode {
    /// `A`: autonomous.
    Autonomous,
    /// `E`: estimated.
    Estimated,
    /// `M`: manual input.
    Manual,
    /// `S`: simulator.
    Simulator,
}

/// GNS navigational status, as sent. It never voids the sentence: the store decides (#69).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum NavigationStatus {
    /// `S`: safe.
    Safe,
    /// `C`: caution.
    Caution,
    /// `U`: unsafe.
    Unsafe,
    /// `V`: navigational status not valid.
    NotValid,
}

/// The values of a valid GLL. Absent fields are `None`, never zero.
#[derive(Debug, Clone, PartialEq)]
pub struct GllData {
    /// Position, or `None` if any of its four fields is empty.
    pub position: Option<Position>,
    /// Mode indicator, or `None` when empty or missing (sentences before NMEA 2.3 have none).
    pub mode: Option<PositionMode>,
}

/// Geographic position, latitude and longitude.
#[derive(Debug, Clone, PartialEq)]
pub struct Gll {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time of the position, if present. Kept when the sentence is void.
    pub time: Option<UtcTime>,
    /// Void, or the values.
    pub status: Validity<GllData>,
}

/// The values of a valid GNS. Absent fields are `None`, never zero.
#[derive(Debug, Clone, PartialEq)]
pub struct GnsData {
    /// One mode per constellation, in the order sent (GPS first, GLONASS second, then the later ones).
    pub modes: Vec<PositionMode>,
    /// Position, or `None` if any of its four fields is empty.
    pub position: Option<Position>,
    /// Satellites in use.
    pub satellites: Option<u8>,
    /// Horizontal dilution of precision.
    pub hdop: Option<f64>,
    /// Antenna altitude above mean sea level, metres.
    pub altitude: Option<f64>,
    /// Geoid separation, metres.
    pub geoid_separation: Option<f64>,
    /// Age of the differential data, seconds.
    pub differential_age: Option<f64>,
    /// Differential reference station ID, 0 to 4095.
    pub differential_station: Option<u16>,
    /// Navigational status, if the sentence has the optional field and it is filled.
    pub navigation_status: Option<NavigationStatus>,
}

/// GNSS fix data of a receiver that uses more than one constellation.
#[derive(Debug, Clone, PartialEq)]
pub struct Gns {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time of the position, if present. Kept when the sentence is void.
    pub time: Option<UtcTime>,
    /// Void, or the values.
    pub status: Validity<GnsData>,
}

/// Time and date, with the local zone.
#[derive(Debug, Clone, PartialEq)]
pub struct Zda {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time, if present.
    pub time: Option<UtcTime>,
    /// Date, if present.
    pub date: Option<Date>,
    /// The local zone as sent: hours and minutes as one signed number of minutes, with the sign of
    /// the hours. It is the time **added to local time to obtain UTC**, so negative east of
    /// Greenwich. For the offset of local time from UTC use [`Zda::utc_offset_minutes`].
    pub local_zone_minutes: Option<i16>,
}

impl Zda {
    /// Minutes that local time is ahead of UTC (east positive): the local zone with its sign turned.
    pub fn utc_offset_minutes(&self) -> Option<i16> {
        // The zone is at most 13 hours 59 minutes, so turning its sign cannot overflow.
        self.local_zone_minutes.map(|minutes| -minutes)
    }
}

/// Heading from a magnetic sensor, with deviation and variation.
#[derive(Debug, Clone, PartialEq)]
pub struct Hdg {
    /// Who sent it.
    pub talker: Talker,
    /// Magnetic heading in [0, 2π) rad.
    pub heading: Option<Angle>,
    /// Magnetic deviation, east positive.
    pub deviation: Option<Angle>,
    /// Magnetic variation, east positive.
    pub variation: Option<Angle>,
}

/// Heading, magnetic.
#[derive(Debug, Clone, PartialEq)]
pub struct Hdm {
    /// Who sent it.
    pub talker: Talker,
    /// Heading in [0, 2π) rad.
    pub heading: Option<Angle>,
}

/// The values of a valid THS.
#[derive(Debug, Clone, PartialEq)]
pub struct ThsData {
    /// True heading in [0, 2π) rad, or `None` when the field is empty.
    pub heading: Option<Angle>,
    /// Who says it is good.
    pub mode: HeadingMode,
}

/// True heading and status.
#[derive(Debug, Clone, PartialEq)]
pub struct Ths {
    /// Who sent it.
    pub talker: Talker,
    /// Void, or the values.
    pub status: Validity<ThsData>,
}

/// What a wind angle is measured against in an MWV (SPEC-0009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindReference {
    /// `R`: relative, the wind felt on the moving boat (apparent wind).
    Relative,
    /// `T`: theoretical, the wind calculated as if the boat stood still: a true wind angle, still
    /// measured from the bow (not from north).
    Theoretical,
}

/// The values of a valid MWV. Absent fields are `None`, never zero.
#[derive(Debug, Clone, PartialEq)]
pub struct MwvData {
    /// Where the wind comes from, clockwise from the bow, in [0, 2π).
    pub angle: Option<Angle>,
    /// What the angle is measured against.
    pub reference: Option<WindReference>,
    /// Wind speed in metres per second.
    pub speed: Option<f64>,
}

/// Wind speed and angle.
#[derive(Debug, Clone, PartialEq)]
pub struct Mwv {
    /// Who sent it.
    pub talker: Talker,
    /// Void (status not `A`), or the values.
    pub status: Validity<MwvData>,
    /// The reference of a void sentence, if it names one (SPEC-0009, criterion 15). `None` for a
    /// valid sentence, whose reference is in [`MwvData`].
    pub void_reference: Option<WindReference>,
}

/// Wind direction and speed, from north.
#[derive(Debug, Clone, PartialEq)]
pub struct Mwd {
    /// Who sent it.
    pub talker: Talker,
    /// Direction the wind comes from, true, in [0, 2π).
    pub direction_true: Option<Angle>,
    /// Direction the wind comes from, magnetic, in [0, 2π).
    pub direction_magnetic: Option<Angle>,
    /// Wind speed in metres per second.
    pub speed: Option<f64>,
}

/// Relative wind speed and angle.
#[derive(Debug, Clone, PartialEq)]
pub struct Vwr {
    /// Who sent it.
    pub talker: Talker,
    /// Where the wind comes from relative to the bow: starboard positive, port negative, in
    /// (-π, π].
    pub angle: Option<Angle>,
    /// Wind speed in metres per second.
    pub speed: Option<f64>,
}

/// True wind speed and angle (SPEC-0012): the wind relative to the bow, corrected for the boat's
/// own motion through the water. Not the apparent wind of [`Vwr`].
#[derive(Debug, Clone, PartialEq)]
pub struct Vwt {
    /// Who sent it.
    pub talker: Talker,
    /// Where the true wind comes from relative to the bow: starboard positive, port negative, in
    /// (-π, π].
    pub angle: Option<Angle>,
    /// True wind speed in metres per second.
    pub speed: Option<f64>,
}

/// Air temperature (SPEC-0012). Not the water temperature of [`Mtw`].
#[derive(Debug, Clone, PartialEq)]
pub struct Mta {
    /// Who sent it.
    pub talker: Talker,
    /// Temperature in kelvin.
    pub temperature: Option<f64>,
}

/// Meteorological composite (SPEC-0012). Every value is read on its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Mda {
    /// Who sent it.
    pub talker: Talker,
    /// Barometric pressure in pascal.
    pub pressure: Option<f64>,
    /// Air temperature in kelvin.
    pub air_temperature: Option<f64>,
    /// Water temperature in kelvin.
    pub water_temperature: Option<f64>,
    /// Relative humidity as a ratio from 0 to 1.
    pub relative_humidity: Option<f64>,
    /// Absolute humidity as a ratio: the percentage the sender gives (SPEC-0012 Decision 4).
    pub absolute_humidity: Option<f64>,
    /// Dew point in kelvin.
    pub dew_point: Option<f64>,
    /// Direction the wind comes from, true, in [0, 2π).
    pub wind_direction_true: Option<Angle>,
    /// Direction the wind comes from, magnetic, in [0, 2π).
    pub wind_direction_magnetic: Option<Angle>,
    /// Wind speed in metres per second.
    pub wind_speed: Option<f64>,
}

/// Water temperature.
#[derive(Debug, Clone, PartialEq)]
pub struct Mtw {
    /// Who sent it.
    pub talker: Talker,
    /// Temperature in kelvin.
    pub temperature: Option<f64>,
}

/// Heading and speed through the water.
#[derive(Debug, Clone, PartialEq)]
pub struct Vhw {
    /// Who sent it.
    pub talker: Talker,
    /// Heading, true, in [0, 2π).
    pub heading_true: Option<Angle>,
    /// Heading, magnetic, in [0, 2π).
    pub heading_magnetic: Option<Angle>,
    /// Speed through the water in metres per second.
    pub speed_through_water: Option<f64>,
}

/// Rate of turn (SPEC-0010).
#[derive(Debug, Clone, PartialEq)]
pub struct Rot {
    /// Who sent it.
    pub talker: Talker,
    /// Void (status not `A`), or the values.
    pub status: Validity<RotData>,
}

/// The values of a valid [`Rot`].
#[derive(Debug, Clone, PartialEq)]
pub struct RotData {
    /// Rate of turn in radians per second, positive when the bow turns to starboard.
    pub rate_of_turn: Option<f64>,
}

/// Rudder angle sensors. Each rudder has its own status, so each is read on its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Rsa {
    /// Who sent it.
    pub talker: Talker,
    /// The starboard (or only) rudder, positive to starboard; `None` if absent or its status is
    /// not `A`.
    pub starboard: Option<Angle>,
    /// The port rudder, positive to starboard; `None` if absent or its status is not `A`.
    pub port: Option<Angle>,
    /// The starboard (or only) rudder's status says its angle is not valid (SPEC-0010, criterion 4).
    pub starboard_void: bool,
    /// The same for the port rudder.
    pub port_void: bool,
}

/// What an [`Rpm`] measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpmSource {
    /// A shaft (`S`).
    Shaft,
    /// An engine (`E`).
    Engine,
}

/// Engine or shaft revolutions and propeller pitch.
#[derive(Debug, Clone, PartialEq)]
pub struct Rpm {
    /// Who sent it.
    pub talker: Talker,
    /// Void (status not `A`), or the values.
    pub status: Validity<RpmData>,
    /// Which engine or shaft a void sentence is about, if it names one. `None` for a valid one.
    pub void_source: Option<(RpmSource, u8)>,
}

/// The values of a valid [`Rpm`].
#[derive(Debug, Clone, PartialEq)]
pub struct RpmData {
    /// Shaft or engine.
    pub source: Option<RpmSource>,
    /// Engine or shaft number, 0 to 255.
    pub number: Option<u8>,
    /// Revolutions per second (hertz).
    pub speed: Option<f64>,
    /// Propeller pitch as a fraction of the maximum, -1 to 1; negative is astern.
    pub pitch: Option<f64>,
}

/// Distance travelled through the water and, from NMEA 3, over the ground.
#[derive(Debug, Clone, PartialEq)]
pub struct Vlw {
    /// Who sent it.
    pub talker: Talker,
    /// Total distance through the water in metres.
    pub water_total: Option<f64>,
    /// Distance through the water since reset in metres.
    pub water_since_reset: Option<f64>,
    /// Total distance over the ground in metres.
    pub ground_total: Option<f64>,
    /// Distance over the ground since reset in metres.
    pub ground_since_reset: Option<f64>,
}

/// Depth below the keel.
#[derive(Debug, Clone, PartialEq)]
pub struct Dbk {
    /// Who sent it.
    pub talker: Talker,
    /// Depth below the keel, metres: from the metres field, else feet, else fathoms.
    pub depth: Option<f64>,
}

/// Depth below the surface.
#[derive(Debug, Clone, PartialEq)]
pub struct Dbs {
    /// Who sent it.
    pub talker: Talker,
    /// Depth below the surface, metres: from the metres field, else feet, else fathoms.
    pub depth: Option<f64>,
}

/// How a GNSS receiver picked its fix mode (GSA).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GsaSelection {
    /// Forced to 2D or 3D by the operator (`M`).
    Manual,
    /// Chosen by the receiver (`A`).
    Automatic,
}

/// The fix mode of a GSA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GsaFix {
    /// No fix (1).
    NoFix,
    /// A two-dimensional fix (2).
    Fix2d,
    /// A three-dimensional fix (3).
    Fix3d,
}

/// Dilution of precision and the satellites used (SPEC-0011).
///
/// A GSA has no validity flag, only a fix mode: read [`Gsa::fix`] before using the dilutions, which
/// describe a position only when there is a fix.
#[derive(Debug, Clone, PartialEq)]
pub struct Gsa {
    /// Who sent it.
    pub talker: Talker,
    /// Manual or automatic selection of the fix mode.
    pub selection: Option<GsaSelection>,
    /// The fix mode.
    pub fix: Option<GsaFix>,
    /// The IDs of the satellites used, in the order sent, without the empty slots.
    pub satellites: Vec<u16>,
    /// Position dilution of precision.
    pub pdop: Option<f64>,
    /// Horizontal dilution of precision.
    pub hdop: Option<f64>,
    /// Vertical dilution of precision.
    pub vdop: Option<f64>,
    /// The GNSS system ID of NMEA 4.11, as the number sent.
    pub system_id: Option<u8>,
}

/// Pseudorange error statistics (SPEC-0011).
#[derive(Debug, Clone, PartialEq)]
pub struct Gst {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time of the fix the statistics belong to.
    pub time: Option<UtcTime>,
    /// RMS of the standard deviation of the range inputs, metres.
    pub rms: Option<f64>,
    /// Standard deviation of the semi-major axis of the error ellipse, metres.
    pub semi_major: Option<f64>,
    /// Standard deviation of the semi-minor axis of the error ellipse, metres.
    pub semi_minor: Option<f64>,
    /// Orientation of the semi-major axis, from true north, in [0, 2π).
    pub orientation: Option<Angle>,
    /// Standard deviation of the latitude error, metres.
    pub latitude_deviation: Option<f64>,
    /// Standard deviation of the longitude error, metres.
    pub longitude_deviation: Option<f64>,
    /// Standard deviation of the altitude error, metres.
    pub altitude_deviation: Option<f64>,
}

/// Satellite fault detection (SPEC-0060): the errors to expect, and the satellite most likely at fault.
#[derive(Debug, Clone, PartialEq)]
pub struct Gbs {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time of the fix the errors belong to.
    pub time: Option<UtcTime>,
    /// Expected error in latitude, metres. Some receivers send it with a sign.
    pub latitude_error: Option<f64>,
    /// Expected error in longitude, metres.
    pub longitude_error: Option<f64>,
    /// Expected error in altitude, metres.
    pub altitude_error: Option<f64>,
    /// The satellite most likely to have failed; `None` when none is suspected.
    pub satellite: Option<u16>,
    /// Probability of missed detection for that satellite, as sent.
    pub missed_detection: Option<f64>,
    /// Estimated bias of that satellite, metres.
    pub bias: Option<f64>,
    /// Standard deviation of the bias, metres.
    pub bias_deviation: Option<f64>,
    /// The GNSS system ID of NMEA 4.10, as the number sent.
    pub system_id: Option<u8>,
    /// The signal ID of NMEA 4.10, as sent.
    pub signal_id: Option<String>,
}

/// How the residuals of a GRS were computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrsMode {
    /// They were used to compute the position of the matching GGA (`0`).
    UsedInFix,
    /// They were computed again after that position (`1`).
    Recomputed,
}

/// Range residuals of the satellites of a fix (SPEC-0060).
#[derive(Debug, Clone, PartialEq)]
pub struct Grs {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time of the fix the residuals belong to.
    pub time: Option<UtcTime>,
    /// How they were computed.
    pub mode: Option<GrsMode>,
    /// The residual of each satellite slot of the matching GSA, metres. An empty slot is `None`, so
    /// that the others keep their place.
    pub residuals: [Option<f64>; 12],
    /// The GNSS system ID of NMEA 4.10, as the number sent.
    pub system_id: Option<u8>,
    /// The signal ID of NMEA 4.10, as sent.
    pub signal_id: Option<String>,
}

/// What an OSD course or speed is referenced to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsdReference {
    /// Bottom tracking log (`B`).
    BottomTrack,
    /// Manually entered (`M`).
    Manual,
    /// Water referenced (`W`).
    Water,
    /// Radar tracking of a fixed target (`R`).
    Radar,
    /// Positioning system ground reference (`P`).
    PositioningSystem,
}

/// Own ship data (SPEC-0011). The status applies to the heading only.
#[derive(Debug, Clone, PartialEq)]
pub struct Osd {
    /// Who sent it.
    pub talker: Talker,
    /// Heading, true, in [0, 2π); `None` if absent or its status is not `A`.
    pub heading: Option<Angle>,
    /// Vessel course, true, in [0, 2π).
    pub course: Option<Angle>,
    /// What the course is referenced to.
    pub course_reference: Option<OsdReference>,
    /// Vessel speed in metres per second.
    pub speed: Option<f64>,
    /// What the speed is referenced to.
    pub speed_reference: Option<OsdReference>,
    /// Set (direction of the current), true, in [0, 2π).
    pub set: Option<Angle>,
    /// Drift (speed of the current) in metres per second.
    pub drift: Option<f64>,
}

/// Datum reference (SPEC-0118): the datum the sender's positions are in.
#[derive(Debug, Clone, PartialEq)]
pub struct Dtm {
    /// Who sent it.
    pub talker: Talker,
    /// Local datum code, as sent (`W84`, `999` for a user datum); not interpreted.
    pub local_datum: Option<String>,
    /// Local datum subdivision code, as sent.
    pub subdivision: Option<String>,
    /// Latitude offset from the reference datum, north positive.
    pub latitude_offset: Option<Angle>,
    /// Longitude offset from the reference datum, east positive.
    pub longitude_offset: Option<Angle>,
    /// Altitude offset in metres.
    pub altitude_offset: Option<f64>,
    /// Reference datum code, as sent.
    pub reference_datum: Option<String>,
}

/// Dual ground and water speed (SPEC-0118), in metres per second: ahead and starboard positive.
/// A speed whose status is not `A` is absent.
#[derive(Debug, Clone, PartialEq)]
pub struct Vbw {
    /// Who sent it.
    pub talker: Talker,
    /// Speed through the water along the hull.
    pub water_longitudinal: Option<f64>,
    /// Speed through the water across the hull.
    pub water_transverse: Option<f64>,
    /// Speed over the ground along the hull.
    pub ground_longitudinal: Option<f64>,
    /// Speed over the ground across the hull.
    pub ground_transverse: Option<f64>,
    /// Speed through the water across the stern.
    pub stern_water_transverse: Option<f64>,
    /// Speed over the ground across the stern.
    pub stern_ground_transverse: Option<f64>,
}

/// What a target's bearing or course is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetReference {
    /// True north.
    True,
    /// The bow of own ship.
    Relative,
}

/// A target's bearing or course.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetAngle {
    /// The angle, in [0, 2π).
    pub angle: Angle,
    /// What it is measured from.
    pub reference: TargetReference,
}

/// How a radar is tracking a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetStatus {
    /// Lost from the tracking process.
    Lost,
    /// Being acquired.
    Acquiring,
    /// Tracked.
    Tracking,
}

/// How a target was acquired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acquisition {
    /// By the radar itself.
    Automatic,
    /// By the operator.
    Manual,
    /// Reported.
    Reported,
}

/// Tracked target message (SPEC-0118).
#[derive(Debug, Clone, PartialEq)]
pub struct Ttm {
    /// Who sent it.
    pub talker: Talker,
    /// Target number, 0 to 1023.
    pub number: Option<u16>,
    /// Distance from own ship in metres.
    pub distance: Option<f64>,
    /// Bearing from own ship.
    pub bearing: Option<TargetAngle>,
    /// Target speed in metres per second.
    pub speed: Option<f64>,
    /// Target course.
    pub course: Option<TargetAngle>,
    /// Distance at the closest point of approach in metres.
    pub cpa: Option<f64>,
    /// Seconds to the closest point of approach; negative once it has passed.
    pub time_to_cpa: Option<f64>,
    /// Target name.
    pub name: Option<String>,
    /// Tracking status.
    pub status: Option<TargetStatus>,
    /// The radar uses this target as its reference.
    pub reference_target: bool,
    /// UTC time of the data.
    pub time: Option<UtcTime>,
    /// How it was acquired.
    pub acquisition: Option<Acquisition>,
}

/// Target latitude and longitude (SPEC-0118).
#[derive(Debug, Clone, PartialEq)]
pub struct Tll {
    /// Who sent it.
    pub talker: Talker,
    /// Target number, 0 to 1023.
    pub number: Option<u16>,
    /// The target's position.
    pub position: Option<Position>,
    /// Target name.
    pub name: Option<String>,
    /// UTC time of the data.
    pub time: Option<UtcTime>,
    /// Tracking status.
    pub status: Option<TargetStatus>,
    /// The radar uses this target as its reference.
    pub reference_target: bool,
}

/// One target and its label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetLabel {
    /// Target number, 0 to 1023.
    pub number: Option<u16>,
    /// The label given to it.
    pub label: Option<String>,
}

/// Target labels (SPEC-0118).
#[derive(Debug, Clone, PartialEq)]
pub struct Tlb {
    /// Who sent it.
    pub talker: Talker,
    /// The labelled targets, in the order sent.
    pub targets: Vec<TargetLabel>,
}

/// A valid sentence of a type this decoder does not (yet) decode.
///
/// For a proprietary sentence (`$P...`) the talker is `"P"` and the sentence type is the rest of
/// the address field (for `$PGRMZ`, `"GRMZ"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    /// Talker identifier as sent.
    pub talker: String,
    /// Sentence formatter as sent (`GLL`, `VDM`...).
    pub sentence_type: String,
}

/// A waypoint identifier exactly as the sender wrote it (SPEC-0013, Decision 4): non-empty ASCII
/// without control characters. The framing already bounds its length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaypointId(String);

impl WaypointId {
    /// The identifier as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A name that can be written to a sentence (SPEC-0022, criterion 6).
    pub fn for_output(text: &str) -> Result<Self, super::encode::EncodeError> {
        super::encode::check_name(text)?;
        Ok(Self(text.to_string()))
    }
}

/// Whether a bearing is true or magnetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BearingReference {
    /// `T`.
    True,
    /// `M`.
    Magnetic,
}

/// A bearing with the reference its sender used. A true and a magnetic bearing are never converted
/// into each other: that needs the variation, which the decoder does not have (SPEC-0013, Decision 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bearing {
    /// The angle, 0 up to but not including 360 degrees.
    pub angle: Angle,
    /// What the angle is measured from.
    pub reference: BearingReference,
}

/// Which way a sender says to steer to get back on the track (`L` or `R`). It is the opposite of the
/// side of the track the boat is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Steer {
    /// `L`.
    Left,
    /// `R`.
    Right,
}

/// A cross-track error as a sender states it: a distance and the way it says to steer. Never a
/// signed number (SPEC-0013, Decision 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrossTrack {
    /// Distance from the track in metres, not negative.
    pub distance: f64,
    /// The way to steer, if the sender gave one.
    pub steer: Option<Steer>,
}

/// The values of a valid APB. Absent fields are `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct ApbData {
    /// Cross-track error.
    pub cross_track: Option<CrossTrack>,
    /// Arrival circle entered (`A`) or not (`V`).
    pub arrival_circle_entered: Option<bool>,
    /// Perpendicular to the track at the waypoint passed (`A`) or not (`V`).
    pub perpendicular_passed: Option<bool>,
    /// Bearing from the origin to the destination waypoint.
    pub bearing_origin_to_destination: Option<Bearing>,
    /// Destination waypoint.
    pub destination: Option<WaypointId>,
    /// Bearing from the present position to the destination.
    pub bearing_to_destination: Option<Bearing>,
    /// The heading the sender says to steer.
    pub heading_to_steer: Option<Bearing>,
    /// Positioning mode (NMEA 2.3 and later); absent when the sentence has none.
    pub mode: Option<PositionMode>,
}

/// APB: autopilot sentence B (SPEC-0013). Another device's statement; nothing here reaches an
/// autopilot.
#[derive(Debug, Clone, PartialEq)]
pub struct Apb {
    /// Talker.
    pub talker: Talker,
    /// Void, or the values.
    pub status: Validity<ApbData>,
}

/// BOD: the bearing from the origin waypoint to the destination waypoint.
#[derive(Debug, Clone, PartialEq)]
pub struct Bod {
    /// Talker.
    pub talker: Talker,
    /// True bearing.
    pub bearing_true: Option<Angle>,
    /// Magnetic bearing.
    pub bearing_magnetic: Option<Angle>,
    /// Destination waypoint.
    pub destination: Option<WaypointId>,
    /// Origin waypoint; absent in a plain GOTO.
    pub origin: Option<WaypointId>,
}

/// BWW: the bearing from the FROM waypoint to the TO waypoint (SPEC-0015); NMEA 4.00 uses it where
/// older equipment sends BOD.
#[derive(Debug, Clone, PartialEq)]
pub struct Bww {
    /// Talker.
    pub talker: Talker,
    /// True bearing.
    pub bearing_true: Option<Angle>,
    /// Magnetic bearing.
    pub bearing_magnetic: Option<Angle>,
    /// The TO waypoint.
    pub destination: Option<WaypointId>,
    /// The FROM waypoint.
    pub origin: Option<WaypointId>,
}

/// WNC: the distance from the FROM waypoint to the TO waypoint (SPEC-0015).
#[derive(Debug, Clone, PartialEq)]
pub struct Wnc {
    /// Talker.
    pub talker: Talker,
    /// Distance in metres.
    pub distance: Option<f64>,
    /// The TO waypoint.
    pub destination: Option<WaypointId>,
    /// The FROM waypoint.
    pub origin: Option<WaypointId>,
}

/// WDC: the great-circle distance from the present position to a waypoint (SPEC-0015).
#[derive(Debug, Clone, PartialEq)]
pub struct Wdc {
    /// Talker.
    pub talker: Talker,
    /// Distance in metres.
    pub distance: Option<f64>,
    /// The waypoint.
    pub waypoint: Option<WaypointId>,
}

/// WDR: the rhumb-line distance from the present position to a waypoint (SPEC-0015).
#[derive(Debug, Clone, PartialEq)]
pub struct Wdr {
    /// Talker.
    pub talker: Talker,
    /// Distance in metres.
    pub distance: Option<f64>,
    /// The waypoint.
    pub waypoint: Option<WaypointId>,
}

/// WFM: whether the sender follows its route by itself (SPEC-0015). Another device's statement;
/// nothing here reaches an autopilot.
#[derive(Debug, Clone, PartialEq)]
pub struct Wfm {
    /// Talker.
    pub talker: Talker,
    /// Automatic route following is on (`A`) or off (`V`).
    pub following_route: Option<bool>,
}

/// VDR: set and drift of the current (SPEC-0015).
#[derive(Debug, Clone, PartialEq)]
pub struct Vdr {
    /// Talker.
    pub talker: Talker,
    /// Direction the current flows towards, true.
    pub set_true: Option<Angle>,
    /// Direction the current flows towards, magnetic.
    pub set_magnetic: Option<Angle>,
    /// Drift (speed of the current) in metres per second.
    pub drift: Option<f64>,
}

/// One satellite of a GSV block (SPEC-0016).
#[derive(Debug, Clone, PartialEq)]
pub struct SatelliteInView {
    /// Satellite id or PRN.
    pub id: Option<u16>,
    /// Elevation above the horizon, -90 to 90 degrees.
    pub elevation: Option<Angle>,
    /// Azimuth, degrees true.
    pub azimuth: Option<Angle>,
    /// Signal-to-noise ratio in dB; `None` for a satellite that is not tracked.
    pub snr_db: Option<f64>,
}

/// One sentence of a GSV group (SPEC-0016); the whole group is `message::SatellitesInView`.
#[derive(Debug, Clone, PartialEq)]
pub struct Gsv {
    /// Talker.
    pub talker: Talker,
    /// Sentences in the group, 1 to 9.
    pub total_sentences: u8,
    /// This sentence's place in the group, 1 to the total.
    pub number: u8,
    /// Satellites in view, as the sender counts them.
    pub satellites_in_view: Option<u8>,
    /// The satellites of this sentence (padding blocks left out).
    pub satellites: Vec<SatelliteInView>,
    /// The signal id of NMEA 4.10 and later, as sent; [`Gsv::signal`] says what it means (SPEC-0016,
    /// Decision 4; SPEC-0032).
    pub signal_id: Option<String>,
}

impl Gsv {
    /// The signal the id names on this talker's system (SPEC-0032), or `None` when there is no id,
    /// the talker names no system or the id is not one hexadecimal digit.
    pub fn signal(&self) -> Option<super::signal::Signal> {
        super::signal::signal(self.talker, self.signal_id.as_deref()?)
    }
}

/// Whether an RTE lists the whole route or the part being sailed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteMode {
    /// `c`: every waypoint of the route.
    Complete,
    /// `w`: the waypoint just left, the one heading to, then the rest.
    Working,
}

/// One sentence of an RTE route (SPEC-0016); the whole route is `message::Route`.
#[derive(Debug, Clone, PartialEq)]
pub struct Rte {
    /// Talker.
    pub talker: Talker,
    /// Sentences in the route, 1 to 9.
    pub total_sentences: u8,
    /// This sentence's place in the route, 1 to the total.
    pub number: u8,
    /// Complete or working route.
    pub mode: Option<RouteMode>,
    /// The route's identifier, as sent.
    pub route_id: Option<WaypointId>,
    /// The waypoints of this sentence, in order.
    pub waypoints: Vec<WaypointId>,
}

/// R00: the waypoints of the active route (SPEC-0016).
#[derive(Debug, Clone, PartialEq)]
pub struct R00 {
    /// Talker.
    pub talker: Talker,
    /// The waypoints, in order.
    pub waypoints: Vec<WaypointId>,
}

/// One transducer group of an XDR, as sent (SPEC-0017).
#[derive(Debug, Clone, PartialEq)]
pub struct Transducer {
    /// The type letter, uninterpreted.
    pub kind: Option<String>,
    /// The measurement, in the sender's unit.
    pub value: Option<f64>,
    /// The unit letter, uninterpreted (several letters stand for two units).
    pub unit: Option<String>,
    /// The sender's name for the transducer.
    pub name: Option<String>,
}

impl Transducer {
    /// The group in SI units, when its type and unit letters are in the table of SPEC-0033; `None`
    /// for any other group, which stays as sent.
    pub fn measurement(&self) -> Option<super::transducer::Measurement> {
        super::transducer::measure(self)
    }
}

/// XDR: every group of a transducer measurement sentence, in order, as sent (SPEC-0017).
#[derive(Debug, Clone, PartialEq)]
pub struct Xdr {
    /// Talker.
    pub talker: Talker,
    /// The groups.
    pub groups: Vec<Transducer>,
}

/// One sentence of a TXT message (SPEC-0018); the whole message is `message::Text`.
#[derive(Debug, Clone, PartialEq)]
pub struct Txt {
    /// Talker.
    pub talker: Talker,
    /// Sentences in the message, 1 to 99.
    pub total_sentences: u8,
    /// This sentence's place in the message, 1 to the total.
    pub number: u8,
    /// The text identifier, 0 to 99; its meaning is the sender's.
    pub text_id: Option<u8>,
    /// The text of this sentence, as sent.
    pub text: Option<String>,
}

/// ALR: the state of one alarm (SPEC-0018). Read only.
#[derive(Debug, Clone, PartialEq)]
pub struct Alr {
    /// Talker.
    pub talker: Talker,
    /// UTC time of the last change of the alarm condition.
    pub time: Option<UtcTime>,
    /// The alarm's number at its source, 0 to 999.
    pub alarm: Option<u16>,
    /// `A`: the threshold is exceeded; `V`: it is not.
    pub threshold_exceeded: Option<bool>,
    /// `A`: acknowledged; `V`: not acknowledged.
    pub acknowledged: Option<bool>,
    /// The alarm's description, as sent.
    pub text: Option<String>,
}

/// ACK: a device acknowledges an alarm (SPEC-0018). Read only.
#[derive(Debug, Clone, PartialEq)]
pub struct Ack {
    /// Talker.
    pub talker: Talker,
    /// The alarm's number at its source, 0 to 999.
    pub alarm: Option<u16>,
}

/// What a receiver reports about its fix (PGRMZ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixDimension {
    /// `1`: no fix.
    NoFix,
    /// `2`: a two-dimensional fix.
    TwoD,
    /// `3`: a three-dimensional fix.
    ThreeD,
}

/// PGRME: Garmin's estimated position error, in metres (SPEC-0018).
#[derive(Debug, Clone, PartialEq)]
pub struct Pgrme {
    /// Estimated horizontal position error.
    pub horizontal: Option<f64>,
    /// Estimated vertical position error.
    pub vertical: Option<f64>,
    /// Overall spherical equivalent position error.
    pub spherical: Option<f64>,
}

/// PGRMZ: Garmin's altitude (SPEC-0018).
#[derive(Debug, Clone, PartialEq)]
pub struct Pgrmz {
    /// Altitude in metres.
    pub altitude: Option<f64>,
    /// The fix the altitude comes from.
    pub fix: Option<FixDimension>,
}

/// PASHR: Ashtech's attitude (SPEC-0018). Angles are signed.
#[derive(Debug, Clone, PartialEq)]
pub struct Pashr {
    /// UTC time.
    pub time: Option<UtcTime>,
    /// True heading, 0 to 360 (360 is 0).
    pub heading: Option<Angle>,
    /// Roll, -180 to 180.
    pub roll: Option<Angle>,
    /// Pitch, -180 to 180.
    pub pitch: Option<Angle>,
    /// Heave in metres.
    pub heave: Option<f64>,
    /// Standard deviation of the roll.
    pub roll_accuracy: Option<Angle>,
    /// Standard deviation of the pitch.
    pub pitch_accuracy: Option<Angle>,
    /// Standard deviation of the heading.
    pub heading_accuracy: Option<Angle>,
    /// The aiding status flag, as sent.
    pub aiding: Option<String>,
    /// The IMU status flag, as sent.
    pub imu: Option<String>,
}

/// The values of a valid BWC or BWR.
#[derive(Debug, Clone, PartialEq)]
pub struct WaypointBearingData {
    /// UTC time of the fix.
    pub time: Option<UtcTime>,
    /// Position of the waypoint.
    pub position: Option<Position>,
    /// True bearing to the waypoint.
    pub bearing_true: Option<Angle>,
    /// Magnetic bearing to the waypoint.
    pub bearing_magnetic: Option<Angle>,
    /// Distance to the waypoint in metres.
    pub distance: Option<f64>,
    /// The waypoint.
    pub waypoint: Option<WaypointId>,
    /// Positioning mode (NMEA 2.3 and later); absent when the sentence has none.
    pub mode: Option<PositionMode>,
}

/// BWC: bearing and distance to a waypoint along a great circle.
#[derive(Debug, Clone, PartialEq)]
pub struct Bwc {
    /// Talker.
    pub talker: Talker,
    /// Void (the mode says the position is not live), or the values.
    pub status: Validity<WaypointBearingData>,
}

/// BWR: bearing and distance to a waypoint along a rhumb line.
#[derive(Debug, Clone, PartialEq)]
pub struct Bwr {
    /// Talker.
    pub talker: Talker,
    /// Void (the mode says the position is not live), or the values.
    pub status: Validity<WaypointBearingData>,
}

/// The values of a valid RMB.
#[derive(Debug, Clone, PartialEq)]
pub struct RmbData {
    /// Cross-track error.
    pub cross_track: Option<CrossTrack>,
    /// Origin waypoint.
    pub origin: Option<WaypointId>,
    /// Destination waypoint.
    pub destination: Option<WaypointId>,
    /// Position of the destination.
    pub destination_position: Option<Position>,
    /// Range to the destination in metres.
    pub range: Option<f64>,
    /// True bearing to the destination.
    pub bearing: Option<Angle>,
    /// Closing velocity towards the destination in metres per second; negative when moving away.
    pub closing_velocity: Option<f64>,
    /// Arrival: `A` is `true`, `V` is `false`. Whether the sender means the circle, the
    /// perpendicular, or either, differs between manuals (SPEC-0013, Sources).
    pub arrival: Option<bool>,
    /// Positioning mode (NMEA 2.3 and later); absent when the sentence has none.
    pub mode: Option<PositionMode>,
}

/// RMB: recommended minimum navigation information.
#[derive(Debug, Clone, PartialEq)]
pub struct Rmb {
    /// Talker.
    pub talker: Talker,
    /// Void (status not `A`, or a mode that is not live), or the values.
    pub status: Validity<RmbData>,
}

/// WPL: the position and name of one waypoint.
#[derive(Debug, Clone, PartialEq)]
pub struct Wpl {
    /// Talker.
    pub talker: Talker,
    /// Position.
    pub position: Option<Position>,
    /// Name.
    pub name: Option<WaypointId>,
}

/// The values of a valid XTE.
#[derive(Debug, Clone, PartialEq)]
pub struct XteData {
    /// Cross-track error.
    pub cross_track: Option<CrossTrack>,
    /// Positioning mode (NMEA 2.3 and later); absent when the sentence has none.
    pub mode: Option<PositionMode>,
}

/// XTE: measured cross-track error.
#[derive(Debug, Clone, PartialEq)]
pub struct Xte {
    /// Talker.
    pub talker: Talker,
    /// Void (a status that is not `A`, or a mode that is not live), or the values.
    pub status: Validity<XteData>,
}

/// The values of a valid WCV.
#[derive(Debug, Clone, PartialEq)]
pub struct WcvData {
    /// Closing velocity in metres per second; negative when moving away.
    pub closing_velocity: Option<f64>,
    /// The waypoint.
    pub waypoint: Option<WaypointId>,
    /// Positioning mode; absent when the sentence has none.
    pub mode: Option<PositionMode>,
}

/// WCV: waypoint closure velocity.
#[derive(Debug, Clone, PartialEq)]
pub struct Wcv {
    /// Talker.
    pub talker: Talker,
    /// Void (a mode that is not live), or the values.
    pub status: Validity<WcvData>,
}

/// ZTG: UTC and time to the destination waypoint.
#[derive(Debug, Clone, PartialEq)]
pub struct Ztg {
    /// Talker.
    pub talker: Talker,
    /// UTC time of observation.
    pub time: Option<UtcTime>,
    /// Time remaining in seconds, up to 99 h 59 min 59.99 s.
    pub time_remaining: Option<f64>,
    /// Destination waypoint.
    pub destination: Option<WaypointId>,
}

/// AAM: waypoint arrival alarm. It has no status: it is never void.
#[derive(Debug, Clone, PartialEq)]
pub struct Aam {
    /// Talker.
    pub talker: Talker,
    /// Arrival circle entered (`A`) or not (`V`).
    pub arrival_circle_entered: Option<bool>,
    /// Perpendicular to the track at the waypoint passed (`A`) or not (`V`).
    pub perpendicular_passed: Option<bool>,
    /// Arrival circle radius in metres.
    pub radius: Option<f64>,
    /// The waypoint.
    pub waypoint: Option<WaypointId>,
}

/// A decoded sentence.
#[derive(Debug, Clone, PartialEq)]
pub enum Sentence {
    /// RMC.
    Rmc(Rmc),
    /// GGA.
    Gga(Gga),
    /// VTG.
    Vtg(Vtg),
    /// HDT.
    Hdt(Hdt),
    /// DPT.
    Dpt(Dpt),
    /// DBT.
    Dbt(Dbt),
    /// GLL.
    Gll(Gll),
    /// GNS.
    Gns(Gns),
    /// ZDA.
    Zda(Zda),
    /// HDG.
    Hdg(Hdg),
    /// HDM.
    Hdm(Hdm),
    /// THS.
    Ths(Ths),
    /// MWV.
    Mwv(Mwv),
    /// MWD.
    Mwd(Mwd),
    /// VWR.
    Vwr(Vwr),
    /// MTW.
    Mtw(Mtw),
    /// VHW.
    Vhw(Vhw),
    /// ROT.
    Rot(Rot),
    /// RSA.
    Rsa(Rsa),
    /// RPM.
    Rpm(Rpm),
    /// VLW.
    Vlw(Vlw),
    /// DBK.
    Dbk(Dbk),
    /// DBS.
    Dbs(Dbs),
    /// GSA.
    Gsa(Gsa),
    /// GBS.
    Gbs(Gbs),
    /// GRS.
    Grs(Grs),
    /// GST.
    Gst(Gst),
    /// OSD.
    Osd(Osd),
    /// APB.
    Apb(Apb),
    /// BOD.
    Bod(Bod),
    /// BWC.
    Bwc(Bwc),
    /// BWR.
    Bwr(Bwr),
    /// RMB.
    Rmb(Rmb),
    /// WPL.
    Wpl(Wpl),
    /// XTE.
    Xte(Xte),
    /// WCV.
    Wcv(Wcv),
    /// ZTG.
    Ztg(Ztg),
    /// AAM.
    Aam(Aam),
    /// MDA.
    Mda(Mda),
    /// MTA.
    Mta(Mta),
    /// VWT.
    Vwt(Vwt),
    /// BWW.
    Bww(Bww),
    /// WNC.
    Wnc(Wnc),
    /// VDR.
    Vdr(Vdr),
    /// WDC.
    Wdc(Wdc),
    /// WDR.
    Wdr(Wdr),
    /// WFM.
    Wfm(Wfm),
    /// GSV (one sentence of the group; see `message::GsvAssembler`).
    Gsv(Gsv),
    /// RTE (one sentence of the route; see `message::RouteAssembler`).
    Rte(Rte),
    /// R00.
    R00(R00),
    /// XDR (transducer measurements, as sent).
    Xdr(Xdr),
    /// TXT (one sentence of a text message; see `message::TextAssembler`).
    Txt(Txt),
    /// ALR (alarm state).
    Alr(Alr),
    /// ACK (alarm acknowledged).
    Ack(Ack),
    /// DTM (datum reference; SPEC-0118).
    Dtm(Dtm),
    /// VBW (dual ground and water speed; SPEC-0118).
    Vbw(Vbw),
    /// TTM (tracked target; SPEC-0118).
    Ttm(Ttm),
    /// TLL (target position; SPEC-0118).
    Tll(Tll),
    /// TLB (target labels; SPEC-0118).
    Tlb(Tlb),
    /// ALF (alert; SPEC-0119).
    Alf(Alf),
    /// ALC (alert list; SPEC-0119).
    Alc(Alc),
    /// ARC (alert command refused; SPEC-0119).
    Arc(Arc),
    /// ACN (alert command; SPEC-0119).
    Acn(Acn),
    /// ALA (system alarm; SPEC-0119).
    Ala(Ala),
    /// HSC (heading steering command; SPEC-0120).
    Hsc(Hsc),
    /// VPW (speed parallel to wind; SPEC-0120).
    Vpw(Vpw),
    /// RSD (radar system data; SPEC-0120).
    Rsd(Rsd),
    /// MSK (beacon receiver control; SPEC-0121).
    Msk(Msk),
    /// MSS (beacon receiver status; SPEC-0121).
    Mss(Mss),
    /// ALM (GPS almanac; SPEC-0121).
    Alm(Alm),
    /// STN (talker number; SPEC-0121).
    Stn(Stn),
    /// FSI (radiotelephone frequencies; SPEC-0121).
    Fsi(Fsi),
    /// SFI (scanning frequencies; SPEC-0121).
    Sfi(Sfi),
    /// APA (autopilot sentence A; SPEC-0122).
    Apa(Apa),
    /// BEC (bearing and distance to a waypoint by dead reckoning; SPEC-0122).
    Bec(Bec),
    /// XTR (cross-track error by dead reckoning; SPEC-0122).
    Xtr(Xtr),
    /// ZFO (UTC and time from the origin waypoint; SPEC-0122).
    Zfo(Zfo),
    /// GTD (position as time differences; SPEC-0122).
    Gtd(Gtd),
    /// RMA (recommended minimum from Loran-C; SPEC-0122).
    Rma(Rma),
    /// TRF (TRANSIT fix; SPEC-0122).
    Trf(Trf),
    /// GLC (Loran-C time differences; SPEC-0124).
    Glc(Glc),
    /// LCD (Loran-C signal data; SPEC-0124).
    Lcd(Lcd),
    /// OLN (Omega lane numbers; SPEC-0124).
    Oln(Oln),
    /// DCN (Decca position; SPEC-0124).
    Dcn(Dcn),
    /// GXA (TRANSIT position; SPEC-0124).
    Gxa(Gxa),
    /// HFB (trawl headrope to footrope and bottom; SPEC-0123).
    Hfb(Hfb),
    /// ITS (second trawl door spread; SPEC-0123).
    Its(Its),
    /// TDS (trawl door spread; SPEC-0123).
    Tds(Tds),
    /// TFI (trawl filling indicator; SPEC-0123).
    Tfi(Tfi),
    /// TPC (trawl position, cartesian; SPEC-0123).
    Tpc(Tpc),
    /// TPR (trawl position relative to the vessel; SPEC-0123).
    Tpr(Tpr),
    /// TPT (trawl position, true; SPEC-0123).
    Tpt(Tpt),
    /// DSC (digital selective calling information; SPEC-0034).
    Dsc(Dsc),
    /// DSE (expanded digital selective calling; SPEC-0034).
    Dse(Dse),
    /// PGRME (Garmin, estimated position error).
    Pgrme(Pgrme),
    /// PGRMM (Garmin, map datum; SPEC-0125).
    Pgrmm(Pgrmm),
    /// A SeaTalk datagram in `STALK` or `PSMDST` (SPEC-0215).
    SeaTalk(SeaTalk),
    /// PNKEP,01 (NKE, target speed; SPEC-0125).
    Pnkep01(Pnkep01),
    /// PNKEP,02 (NKE, course on the next tack; SPEC-0125).
    Pnkep02(Pnkep02),
    /// PNKEP,03 (NKE, optimum angle and performance; SPEC-0125).
    Pnkep03(Pnkep03),
    /// PRDID (RD Instruments, attitude; SPEC-0125).
    Prdid(Prdid),
    /// PHTRO (attitude with direction letters; SPEC-0125).
    Phtro(Phtro),
    /// PSKPDPT (Skipper, depth; SPEC-0125).
    Pskpdpt(Pskpdpt),
    /// PSXN,20 (Seapath, quality; SPEC-0125).
    Psxn20(Psxn20),
    /// PSXN,23 (Seapath, attitude and heave; SPEC-0125).
    Psxn23(Psxn23),
    /// PTNL,AVR (Trimble, moving baseline attitude; SPEC-0125).
    Ptnlavr(Ptnlavr),
    /// PFEC,GPatt (Furuno, attitude; SPEC-0125).
    Pfecatt(Pfecatt),
    /// PFEC,GPhve (Furuno, heave; SPEC-0125).
    Pfechve(Pfechve),
    /// PGRMZ (Garmin, altitude).
    Pgrmz(Pgrmz),
    /// PASHR (Ashtech, attitude).
    Pashr(Pashr),
    /// VDM or VDO (one sentence of an AIS message; see `message::AisAssembler`).
    Vdm(Vdm),
    /// Valid, but not a type in [`SUPPORTED`].
    Unsupported(Unsupported),
}

impl Sentence {
    /// The three-letter sentence type (`"RMC"`), also for [`Sentence::Unsupported`].
    pub fn sentence_type(&self) -> &str {
        match self {
            Sentence::Rmc(_) => "RMC",
            Sentence::Gga(_) => "GGA",
            Sentence::Vtg(_) => "VTG",
            Sentence::Hdt(_) => "HDT",
            Sentence::Dpt(_) => "DPT",
            Sentence::Dbt(_) => "DBT",
            Sentence::Gll(_) => "GLL",
            Sentence::Gns(_) => "GNS",
            Sentence::Zda(_) => "ZDA",
            Sentence::Hdg(_) => "HDG",
            Sentence::Hdm(_) => "HDM",
            Sentence::Ths(_) => "THS",
            Sentence::Mwv(_) => "MWV",
            Sentence::Mwd(_) => "MWD",
            Sentence::Vwr(_) => "VWR",
            Sentence::Mtw(_) => "MTW",
            Sentence::Vhw(_) => "VHW",
            Sentence::Rot(_) => "ROT",
            Sentence::Rsa(_) => "RSA",
            Sentence::Rpm(_) => "RPM",
            Sentence::Vlw(_) => "VLW",
            Sentence::Dbk(_) => "DBK",
            Sentence::Dbs(_) => "DBS",
            Sentence::Gsa(_) => "GSA",
            Sentence::Gbs(_) => "GBS",
            Sentence::Grs(_) => "GRS",
            Sentence::Gst(_) => "GST",
            Sentence::Osd(_) => "OSD",
            Sentence::Dtm(_) => "DTM",
            Sentence::Vbw(_) => "VBW",
            Sentence::Ttm(_) => "TTM",
            Sentence::Tll(_) => "TLL",
            Sentence::Tlb(_) => "TLB",
            Sentence::Alf(_) => "ALF",
            Sentence::Alc(_) => "ALC",
            Sentence::Arc(_) => "ARC",
            Sentence::Acn(_) => "ACN",
            Sentence::Ala(_) => "ALA",
            Sentence::Hsc(_) => "HSC",
            Sentence::Vpw(_) => "VPW",
            Sentence::Rsd(_) => "RSD",
            Sentence::Msk(_) => "MSK",
            Sentence::Mss(_) => "MSS",
            Sentence::Alm(_) => "ALM",
            Sentence::Stn(_) => "STN",
            Sentence::Fsi(_) => "FSI",
            Sentence::Sfi(_) => "SFI",
            Sentence::Apa(_) => "APA",
            Sentence::Bec(_) => "BEC",
            Sentence::Xtr(_) => "XTR",
            Sentence::Zfo(_) => "ZFO",
            Sentence::Gtd(_) => "GTD",
            Sentence::Rma(_) => "RMA",
            Sentence::Trf(_) => "TRF",
            Sentence::Glc(_) => "GLC",
            Sentence::Lcd(_) => "LCD",
            Sentence::Oln(_) => "OLN",
            Sentence::Dcn(_) => "DCN",
            Sentence::Gxa(_) => "GXA",
            Sentence::Hfb(_) => "HFB",
            Sentence::Its(_) => "ITS",
            Sentence::Tds(_) => "TDS",
            Sentence::Tfi(_) => "TFI",
            Sentence::Tpc(_) => "TPC",
            Sentence::Tpr(_) => "TPR",
            Sentence::Tpt(_) => "TPT",
            Sentence::Apb(_) => "APB",
            Sentence::Bod(_) => "BOD",
            Sentence::Bwc(_) => "BWC",
            Sentence::Bwr(_) => "BWR",
            Sentence::Rmb(_) => "RMB",
            Sentence::Wpl(_) => "WPL",
            Sentence::Xte(_) => "XTE",
            Sentence::Wcv(_) => "WCV",
            Sentence::Ztg(_) => "ZTG",
            Sentence::Aam(_) => "AAM",
            Sentence::Mda(_) => "MDA",
            Sentence::Mta(_) => "MTA",
            Sentence::Vwt(_) => "VWT",
            Sentence::Bww(_) => "BWW",
            Sentence::Wnc(_) => "WNC",
            Sentence::Vdr(_) => "VDR",
            Sentence::Wdc(_) => "WDC",
            Sentence::Wdr(_) => "WDR",
            Sentence::Wfm(_) => "WFM",
            Sentence::Gsv(_) => "GSV",
            Sentence::Rte(_) => "RTE",
            Sentence::R00(_) => "R00",
            Sentence::Xdr(_) => "XDR",
            Sentence::Txt(_) => "TXT",
            Sentence::Alr(_) => "ALR",
            Sentence::Ack(_) => "ACK",
            Sentence::Dsc(_) => "DSC",
            Sentence::Dse(_) => "DSE",
            Sentence::Pgrme(_) => "GRME",
            Sentence::Pgrmm(_) => "GRMM",
            Sentence::SeaTalk(_) => seatalk::SENTENCE_TYPE,
            Sentence::Pnkep01(_) => "NKEP,01",
            Sentence::Pnkep02(_) => "NKEP,02",
            Sentence::Pnkep03(_) => "NKEP,03",
            Sentence::Prdid(_) => "RDID",
            Sentence::Phtro(_) => "HTRO",
            Sentence::Pskpdpt(_) => "SKPDPT",
            Sentence::Psxn20(_) => "SXN,20",
            Sentence::Psxn23(_) => "SXN,23",
            Sentence::Ptnlavr(_) => "TNL,AVR",
            Sentence::Pfecatt(_) => "FEC,GPatt",
            Sentence::Pfechve(_) => "FEC,GPhve",
            Sentence::Pgrmz(_) => "GRMZ",
            Sentence::Vdm(x) => {
                if x.own {
                    "VDO"
                } else {
                    "VDM"
                }
            }
            Sentence::Pashr(_) => "ASHR",
            Sentence::Unsupported(u) => &u.sentence_type,
        }
    }

    /// The talker identifier as text (`"GP"`), also for [`Sentence::Unsupported`].
    pub fn talker(&self) -> &str {
        match self {
            Sentence::Rmc(x) => x.talker.as_str(),
            Sentence::Gga(x) => x.talker.as_str(),
            Sentence::Vtg(x) => x.talker.as_str(),
            Sentence::Hdt(x) => x.talker.as_str(),
            Sentence::Dpt(x) => x.talker.as_str(),
            Sentence::Dbt(x) => x.talker.as_str(),
            Sentence::Gll(x) => x.talker.as_str(),
            Sentence::Gns(x) => x.talker.as_str(),
            Sentence::Zda(x) => x.talker.as_str(),
            Sentence::Hdg(x) => x.talker.as_str(),
            Sentence::Hdm(x) => x.talker.as_str(),
            Sentence::Ths(x) => x.talker.as_str(),
            Sentence::Mwv(x) => x.talker.as_str(),
            Sentence::Mwd(x) => x.talker.as_str(),
            Sentence::Vwr(x) => x.talker.as_str(),
            Sentence::Mtw(x) => x.talker.as_str(),
            Sentence::Vhw(x) => x.talker.as_str(),
            Sentence::Rot(x) => x.talker.as_str(),
            Sentence::Rsa(x) => x.talker.as_str(),
            Sentence::Rpm(x) => x.talker.as_str(),
            Sentence::Vlw(x) => x.talker.as_str(),
            Sentence::Dbk(x) => x.talker.as_str(),
            Sentence::Dbs(x) => x.talker.as_str(),
            Sentence::Gsa(x) => x.talker.as_str(),
            Sentence::Gbs(x) => x.talker.as_str(),
            Sentence::Grs(x) => x.talker.as_str(),
            Sentence::Gst(x) => x.talker.as_str(),
            Sentence::Osd(x) => x.talker.as_str(),
            Sentence::Dtm(x) => x.talker.as_str(),
            Sentence::Vbw(x) => x.talker.as_str(),
            Sentence::Ttm(x) => x.talker.as_str(),
            Sentence::Tll(x) => x.talker.as_str(),
            Sentence::Tlb(x) => x.talker.as_str(),
            Sentence::Alf(x) => x.talker.as_str(),
            Sentence::Alc(x) => x.talker.as_str(),
            Sentence::Arc(x) => x.talker.as_str(),
            Sentence::Acn(x) => x.talker.as_str(),
            Sentence::Ala(x) => x.talker.as_str(),
            Sentence::Hsc(x) => x.talker.as_str(),
            Sentence::Vpw(x) => x.talker.as_str(),
            Sentence::Rsd(x) => x.talker.as_str(),
            Sentence::Msk(x) => x.talker.as_str(),
            Sentence::Mss(x) => x.talker.as_str(),
            Sentence::Alm(x) => x.talker.as_str(),
            Sentence::Stn(x) => x.talker.as_str(),
            Sentence::Fsi(x) => x.talker.as_str(),
            Sentence::Sfi(x) => x.talker.as_str(),
            Sentence::Apa(x) => x.talker.as_str(),
            Sentence::Bec(x) => x.talker.as_str(),
            Sentence::Xtr(x) => x.talker.as_str(),
            Sentence::Zfo(x) => x.talker.as_str(),
            Sentence::Gtd(x) => x.talker.as_str(),
            Sentence::Rma(x) => x.talker.as_str(),
            Sentence::Trf(x) => x.talker.as_str(),
            Sentence::Glc(x) => x.talker.as_str(),
            Sentence::Lcd(x) => x.talker.as_str(),
            Sentence::Oln(x) => x.talker.as_str(),
            Sentence::Dcn(x) => x.talker.as_str(),
            Sentence::Gxa(x) => x.talker.as_str(),
            Sentence::Hfb(x) => x.talker.as_str(),
            Sentence::Its(x) => x.talker.as_str(),
            Sentence::Tds(x) => x.talker.as_str(),
            Sentence::Tfi(x) => x.talker.as_str(),
            Sentence::Tpc(x) => x.talker.as_str(),
            Sentence::Tpr(x) => x.talker.as_str(),
            Sentence::Tpt(x) => x.talker.as_str(),
            Sentence::Apb(x) => x.talker.as_str(),
            Sentence::Bod(x) => x.talker.as_str(),
            Sentence::Bwc(x) => x.talker.as_str(),
            Sentence::Bwr(x) => x.talker.as_str(),
            Sentence::Rmb(x) => x.talker.as_str(),
            Sentence::Wpl(x) => x.talker.as_str(),
            Sentence::Xte(x) => x.talker.as_str(),
            Sentence::Wcv(x) => x.talker.as_str(),
            Sentence::Ztg(x) => x.talker.as_str(),
            Sentence::Aam(x) => x.talker.as_str(),
            Sentence::Mda(x) => x.talker.as_str(),
            Sentence::Mta(x) => x.talker.as_str(),
            Sentence::Vwt(x) => x.talker.as_str(),
            Sentence::Bww(x) => x.talker.as_str(),
            Sentence::Wnc(x) => x.talker.as_str(),
            Sentence::Vdr(x) => x.talker.as_str(),
            Sentence::Wdc(x) => x.talker.as_str(),
            Sentence::Wdr(x) => x.talker.as_str(),
            Sentence::Wfm(x) => x.talker.as_str(),
            Sentence::Gsv(x) => x.talker.as_str(),
            Sentence::Rte(x) => x.talker.as_str(),
            Sentence::R00(x) => x.talker.as_str(),
            Sentence::Xdr(x) => x.talker.as_str(),
            Sentence::Txt(x) => x.talker.as_str(),
            Sentence::Alr(x) => x.talker.as_str(),
            Sentence::Ack(x) => x.talker.as_str(),
            Sentence::Dsc(x) => x.talker.as_str(),
            Sentence::Dse(x) => x.talker.as_str(),
            Sentence::SeaTalk(_) => seatalk::TALKER,
            Sentence::Pgrme(_)
            | Sentence::Pgrmz(_)
            | Sentence::Pashr(_)
            | Sentence::Pgrmm(_)
            | Sentence::Pnkep01(_)
            | Sentence::Pnkep02(_)
            | Sentence::Pnkep03(_)
            | Sentence::Prdid(_)
            | Sentence::Phtro(_)
            | Sentence::Pskpdpt(_)
            | Sentence::Psxn20(_)
            | Sentence::Psxn23(_)
            | Sentence::Ptnlavr(_)
            | Sentence::Pfecatt(_)
            | Sentence::Pfechve(_) => "P",
            Sentence::Vdm(x) => x.talker.as_str(),
            Sentence::Unsupported(u) => &u.talker,
        }
    }
}

/// The field a [`ParseError`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// A byte or a value of a SeaTalk datagram.
    Datagram,
    /// UTC time.
    Time,
    /// Date.
    Date,
    /// Latitude.
    Latitude,
    /// Longitude.
    Longitude,
    /// Speed over ground (knots or km/h).
    Speed,
    /// Course over ground, true.
    Course,
    /// Course over ground, magnetic.
    MagneticCourse,
    /// Magnetic variation.
    MagneticVariation,
    /// Heading.
    Heading,
    /// GGA fix quality.
    Quality,
    /// Satellites in use.
    Satellites,
    /// Horizontal dilution of precision.
    Hdop,
    /// Antenna altitude.
    Altitude,
    /// Geoid separation.
    GeoidSeparation,
    /// Depth.
    Depth,
    /// Transducer offset.
    DepthOffset,
    /// Magnetic deviation.
    MagneticDeviation,
    /// A mode indicator.
    Mode,
    /// GNS navigational status.
    NavigationStatus,
    /// Wind angle.
    WindAngle,
    /// Wind direction, true.
    WindDirection,
    /// Wind direction, magnetic.
    MagneticWindDirection,
    /// Wind speed.
    WindSpeed,
    /// A wind reference letter.
    Reference,
    /// Water temperature.
    Temperature,
    /// Heading, magnetic.
    MagneticHeading,
    /// Rate of turn.
    RateOfTurn,
    /// Rudder angle.
    RudderAngle,
    /// RPM source letter.
    Source,
    /// Engine or shaft number.
    Number,
    /// Engine or shaft revolutions.
    Revolutions,
    /// Propeller pitch.
    Pitch,
    /// Distance travelled.
    Distance,
    /// GSA fix mode.
    FixMode,
    /// GSA satellite ID.
    Satellite,
    /// Dilution of precision.
    Dilution,
    /// GSA GNSS system ID.
    System,
    /// A GST error statistic: the RMS residual, an ellipse axis or a deviation.
    Deviation,
    /// GST error ellipse orientation.
    Orientation,
    /// OSD set.
    Set,
    /// OSD drift.
    Drift,
    /// MDA barometric pressure.
    Pressure,
    /// MDA humidity.
    Humidity,
    /// Age of differential data.
    DifferentialAge,
    /// Differential reference station ID.
    DifferentialStation,
    /// A waypoint identifier.
    WaypointId,
    /// A bearing.
    Bearing,
    /// A bearing reference letter (`T` or `M`).
    BearingReference,
    /// A cross-track error.
    CrossTrack,
    /// The direction to steer (`L` or `R`).
    Steer,
    /// An arrival flag (`A` or `V`).
    Arrival,
    /// The WFM route following flag (`A` or `V`).
    RouteFollowing,
    /// Closing velocity towards a waypoint.
    ClosingVelocity,
    /// Arrival circle radius.
    Radius,
    /// Range to a waypoint.
    Range,
    /// Total number of sentences in a multi-sentence message.
    Total,
    /// Elevation of a satellite.
    Elevation,
    /// Azimuth of a satellite.
    Azimuth,
    /// Signal-to-noise ratio of a satellite.
    Snr,
    /// Signal id of a GSV.
    SignalId,
    /// Transducer type letter of an XDR group.
    TransducerType,
    /// Measurement value of an XDR group.
    Value,
    /// Unit letter of an XDR group.
    Unit,
    /// Transducer name of an XDR group.
    Name,
    /// Text of a TXT or an ALR.
    Text,
    /// Text identifier of a TXT.
    TextId,
    /// Alarm number of an ALR or an ACK.
    Alarm,
    /// Alarm condition of an ALR.
    Condition,
    /// Acknowledge state of an ALR.
    Acknowledge,
    /// Format specifier of a DSC.
    DscFormat,
    /// Address or distress MMSI of a DSC or a DSE.
    DscAddress,
    /// Two-digit code of a DSC or a DSE (category, nature, telecommand, data set).
    DscCode,
    /// Position field of a DSC.
    DscPosition,
    /// Time field of a DSC.
    DscTime,
    /// End of sequence of a DSC.
    DscEnd,
    /// Expansion indicator of a DSC.
    DscExpansion,
    /// Flag of a DSE.
    DseFlag,
    /// Roll angle.
    Roll,
    /// Heave.
    Heave,
    /// Accuracy estimate of an angle.
    Accuracy,
    /// Estimated position error.
    Error,
    /// Status flag of a vendor sentence.
    Status,
    /// Sequence id of a multi-sentence AIS message.
    Sequence,
    /// Radio channel of an AIS message.
    Channel,
    /// Armored payload of an AIS message.
    Payload,
    /// Number of padding bits at the end of an AIS payload.
    FillBits,
    /// Probability of missed detection (GBS).
    Probability,
    /// Bias of a satellite (GBS).
    Bias,
    /// Range residual (GRS).
    Residual,
    /// A datum code.
    Datum,
    /// A radar target number.
    TargetNumber,
    /// Time to the closest point of approach.
    TimeToCpa,
    /// Alert category letter.
    AlertCategory,
    /// Alert priority letter.
    AlertPriority,
    /// Alert state letter.
    AlertState,
    /// Alert command letter.
    AlertCommand,
    /// Alert identifier or alarm type.
    AlertIdentifier,
    /// Equipment or alert instance.
    Instance,
    /// Alert revision counter.
    Revision,
    /// Alert escalation counter.
    Escalation,
    /// Count of entries.
    Entries,
    /// A radio frequency.
    Frequency,
    /// An interval between reports.
    Interval,
    /// A beacon bit rate.
    BitRate,
    /// A signal strength or ratio.
    Signal,
    /// An almanac value.
    Almanac,
    /// A transmitter power level.
    Power,
    /// A Loran-C time difference.
    TimeDifference,
    /// A count of iterations or intervals.
    Count,
    /// A trawl catch sensor state.
    CatchSensor,
    /// A Loran-C or Omega signal number.
    SignalValue,
    /// A sailing performance figure.
    Performance,
}

/// Why a sentence was rejected. A valid sentence that is merely not supported is not an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// Framing or checksum failed (SPEC-0002), passed through unchanged.
    Sentence(SentenceError),
    /// The address field is not upper-case letters and digits, or is too short: a standard address
    /// holds a two-letter talker and a sentence type, a proprietary one `P` and a manufacturer code.
    InvalidAddress,
    /// Too few or too many fields for the sentence type.
    FieldCount {
        /// Number of data fields found after the address.
        found: usize,
    },
    /// Not a plain decimal number: non-numeric, `nan`, `inf`, or with an exponent.
    InvalidNumber(Field),
    /// A number outside the range allowed for the field. Never clamped.
    OutOfRange(Field),
    /// A hemisphere letter is missing or is not N or S (latitude) or E or W (longitude).
    InvalidHemisphere(Field),
    /// A unit letter is missing or is not the one the field requires.
    InvalidUnit(Field),
    /// The date is malformed or impossible.
    InvalidDate,
    /// The time is malformed or impossible.
    InvalidTime,
    /// A VTG whose knots and km/h speeds differ by more than 0.1 kn.
    InconsistentSpeed,
    /// An MDA whose two pressures differ by more than their printed precision allows.
    InconsistentPressure,
    /// A WNC whose two distances differ by more than their printed precision allows.
    InconsistentDistance,
    /// An empty waypoint entry in the middle of a route list.
    EmptyRouteEntry,
    /// A mode or status indicator that is too long or is not made of the letters it may hold.
    InvalidIndicator(Field),
    /// A ZDA local zone that is malformed, out of range or only half there.
    InvalidLocalZone,
    /// A waypoint identifier with an ASCII control character.
    InvalidWaypointId(Field),
    /// A duration that is not `hhmmss` with optional decimals, with minutes and seconds below 60.
    InvalidDuration,
}

/// The radio channel of an AIS sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisChannel {
    /// `A`: 161.975 MHz.
    A,
    /// `B`: 162.025 MHz.
    B,
    /// `1`: channel A as some receivers write it.
    One,
    /// `2`: channel B as some receivers write it.
    Two,
}

/// VDM or VDO: one sentence of an AIS message (SPEC-0019).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vdm {
    /// Who sent it (`AI`, `BS`, `SA`...).
    pub talker: Talker,
    /// True for VDO (this ship's own transponder), false for VDM (another station).
    pub own: bool,
    /// Sentences in the message, 1 to 9.
    pub total_sentences: u8,
    /// This sentence's place, 1 to the total.
    pub number: u8,
    /// Ties the sentences of one message together; absent on single-sentence messages.
    pub sequence: Option<u8>,
    /// Channel, if given.
    pub channel: Option<AisChannel>,
    /// The armored payload of this sentence, only the characters of the 6-bit alphabet.
    pub payload: String,
    /// Padding bits at the end of this payload, 0 to 5 (only the last sentence has any).
    pub fill_bits: u8,
}

/// Decodes the fields of one sentence type. Called only after the field count has been checked.
type Decoder = fn(Talker, &[&str]) -> Result<Sentence, ParseError>;

/// One sentence type the decoder supports.
#[derive(Debug, Clone, Copy)]
pub struct SupportedSentence {
    /// Three-letter sentence type, upper case.
    pub sentence_type: &'static str,
    /// The fields that may be empty, each by name. The test corpus needs a valid example with that
    /// field absent for every name listed here (SPEC-0005 criterion 15).
    pub absent_cases: &'static [&'static str],
    /// Fewest data fields after the address.
    min_fields: usize,
    /// Most data fields after the address: the standard's fields plus any it allows to be added.
    max_fields: usize,
    decode: Decoder,
}

/// The one table of supported sentence types. [`parse`] dispatches from it, and
/// `every_supported_sentence_has_examples` reads it: adding an entry without tests fails the build.
pub const SUPPORTED: &[SupportedSentence] = &[
    SupportedSentence {
        sentence_type: "RMC",
        absent_cases: &[
            "time",
            "date",
            "position",
            "speed",
            "course",
            "variation",
            "mode",
            "navigation_status",
        ],
        // Eleven fields, then the mode (NMEA 2.3) and navigation status (NMEA 4.1).
        min_fields: 11,
        max_fields: 13,
        decode: decode_rmc,
    },
    SupportedSentence {
        sentence_type: "GGA",
        absent_cases: &[
            "time",
            "position",
            "quality",
            "satellites",
            "hdop",
            "altitude",
            "geoid_separation",
        ],
        min_fields: 13,
        max_fields: 15,
        decode: decode_gga,
    },
    SupportedSentence {
        sentence_type: "VTG",
        absent_cases: &["course_true", "course_magnetic", "speed", "mode"],
        // Eight fields; the mode indicator (NMEA 2.3) is optional.
        min_fields: 8,
        max_fields: 9,
        decode: decode_vtg,
    },
    SupportedSentence {
        sentence_type: "HDT",
        absent_cases: &["heading"],
        min_fields: 2,
        max_fields: 2,
        decode: decode_hdt,
    },
    SupportedSentence {
        sentence_type: "DPT",
        absent_cases: &["depth", "offset"],
        // Depth and offset; the maximum range (NMEA 3.0) is optional and ignored.
        min_fields: 2,
        max_fields: 3,
        decode: decode_dpt,
    },
    SupportedSentence {
        sentence_type: "DBT",
        absent_cases: &["depth"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_dbt,
    },
    SupportedSentence {
        sentence_type: "GLL",
        absent_cases: &["time", "position", "mode"],
        // Six fields; the mode indicator (NMEA 2.3) is optional.
        min_fields: 6,
        max_fields: 7,
        decode: decode_gll,
    },
    SupportedSentence {
        sentence_type: "GNS",
        absent_cases: &[
            "time",
            "position",
            "satellites",
            "hdop",
            "altitude",
            "geoid_separation",
            "differential_age",
            "differential_station",
            "navigation_status",
        ],
        // Twelve fields; the navigational status (NMEA 4.1) is optional.
        min_fields: 12,
        max_fields: 13,
        decode: decode_gns,
    },
    SupportedSentence {
        sentence_type: "ZDA",
        absent_cases: &["time", "date", "local_zone"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_zda,
    },
    SupportedSentence {
        sentence_type: "HDG",
        absent_cases: &["heading", "deviation", "variation"],
        min_fields: 5,
        max_fields: 5,
        decode: decode_hdg,
    },
    SupportedSentence {
        sentence_type: "HDM",
        absent_cases: &["heading"],
        min_fields: 2,
        max_fields: 2,
        decode: decode_hdm,
    },
    SupportedSentence {
        sentence_type: "THS",
        absent_cases: &["heading"],
        min_fields: 2,
        max_fields: 2,
        decode: decode_ths,
    },
    SupportedSentence {
        sentence_type: "MWV",
        absent_cases: &["angle", "reference", "speed"],
        min_fields: 5,
        max_fields: 5,
        decode: decode_mwv,
    },
    SupportedSentence {
        sentence_type: "MWD",
        absent_cases: &["direction_true", "direction_magnetic", "speed"],
        min_fields: 8,
        max_fields: 8,
        decode: decode_mwd,
    },
    SupportedSentence {
        sentence_type: "VWR",
        absent_cases: &["angle", "speed"],
        min_fields: 8,
        max_fields: 8,
        decode: decode_vwr,
    },
    SupportedSentence {
        sentence_type: "MTW",
        absent_cases: &["temperature"],
        min_fields: 2,
        max_fields: 2,
        decode: decode_mtw,
    },
    SupportedSentence {
        sentence_type: "VHW",
        absent_cases: &["heading_true", "heading_magnetic", "speed"],
        min_fields: 8,
        max_fields: 8,
        decode: decode_vhw,
    },
    // SPEC-0010 group 3.
    SupportedSentence {
        sentence_type: "ROT",
        absent_cases: &["rate_of_turn"],
        min_fields: 2,
        max_fields: 2,
        decode: decode_rot,
    },
    SupportedSentence {
        sentence_type: "RSA",
        absent_cases: &["starboard", "port"],
        min_fields: 4,
        max_fields: 4,
        decode: decode_rsa,
    },
    SupportedSentence {
        sentence_type: "RPM",
        absent_cases: &["source", "number", "speed", "pitch"],
        min_fields: 5,
        max_fields: 5,
        decode: decode_rpm,
    },
    SupportedSentence {
        sentence_type: "VLW",
        absent_cases: &[
            "water_total",
            "water_since_reset",
            "ground_total",
            "ground_since_reset",
        ],
        // Four fields, or eight from NMEA 3: nothing in between (checked by the decoder).
        min_fields: 4,
        max_fields: 8,
        decode: decode_vlw,
    },
    SupportedSentence {
        sentence_type: "DBK",
        absent_cases: &["depth"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_dbk,
    },
    SupportedSentence {
        sentence_type: "DBS",
        absent_cases: &["depth"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_dbs,
    },
    // SPEC-0011 group 4.
    SupportedSentence {
        sentence_type: "GSA",
        absent_cases: &["selection", "fix", "pdop", "hdop", "vdop", "system_id"],
        // Seventeen fields; the GNSS system ID (NMEA 4.11) is optional. Some receivers have 24
        // satellite slots instead of 12, which makes 29.
        min_fields: 17,
        max_fields: 29,
        decode: decode_gsa,
    },
    SupportedSentence {
        sentence_type: "GST",
        absent_cases: &[
            "time",
            "rms",
            "semi_major",
            "semi_minor",
            "orientation",
            "latitude_deviation",
            "longitude_deviation",
            "altitude_deviation",
        ],
        min_fields: 8,
        max_fields: 8,
        decode: decode_gst,
    },
    // SPEC-0060.
    SupportedSentence {
        sentence_type: "GBS",
        absent_cases: &[
            "time",
            "latitude_error",
            "longitude_error",
            "altitude_error",
            "satellite",
            "missed_detection",
            "bias",
            "bias_deviation",
            "system_id",
            "signal_id",
        ],
        // Eight fields; the system and signal IDs came with NMEA 4.10.
        min_fields: 8,
        max_fields: 10,
        decode: decode_gbs,
    },
    SupportedSentence {
        sentence_type: "GRS",
        absent_cases: &["time", "mode", "residual", "system_id", "signal_id"],
        // Fourteen fields; the system and signal IDs came with NMEA 4.10.
        min_fields: 14,
        max_fields: 16,
        decode: decode_grs,
    },
    SupportedSentence {
        sentence_type: "OSD",
        absent_cases: &[
            "heading",
            "course",
            "course_reference",
            "speed",
            "speed_reference",
            "set",
            "drift",
        ],
        min_fields: 9,
        max_fields: 9,
        decode: decode_osd,
    },
    SupportedSentence {
        sentence_type: "APB",
        absent_cases: &[
            "cross_track",
            "arrival_circle",
            "perpendicular",
            "bearing_origin",
            "destination",
            "bearing_destination",
            "heading_to_steer",
            "mode",
        ],
        min_fields: 14,
        max_fields: 15,
        decode: decode_apb,
    },
    SupportedSentence {
        sentence_type: "BOD",
        absent_cases: &["bearing_true", "bearing_magnetic", "destination", "origin"],
        min_fields: 5,
        max_fields: 6,
        decode: decode_bod,
    },
    SupportedSentence {
        sentence_type: "BWC",
        absent_cases: &[
            "time",
            "position",
            "bearing_true",
            "bearing_magnetic",
            "distance",
            "waypoint",
            "mode",
        ],
        min_fields: 12,
        max_fields: 13,
        decode: decode_bwc,
    },
    SupportedSentence {
        sentence_type: "BWR",
        absent_cases: &[
            "time",
            "position",
            "bearing_true",
            "bearing_magnetic",
            "distance",
            "waypoint",
            "mode",
        ],
        min_fields: 12,
        max_fields: 13,
        decode: decode_bwr,
    },
    SupportedSentence {
        sentence_type: "RMB",
        absent_cases: &[
            "cross_track",
            "origin",
            "destination",
            "position",
            "range",
            "bearing",
            "closing_velocity",
            "arrival",
            "mode",
        ],
        min_fields: 13,
        max_fields: 14,
        decode: decode_rmb,
    },
    SupportedSentence {
        sentence_type: "WPL",
        absent_cases: &["position", "name"],
        min_fields: 5,
        max_fields: 5,
        decode: decode_wpl,
    },
    SupportedSentence {
        sentence_type: "XTE",
        absent_cases: &["cross_track", "mode"],
        min_fields: 5,
        max_fields: 6,
        decode: decode_xte,
    },
    SupportedSentence {
        sentence_type: "WCV",
        absent_cases: &["closing_velocity", "waypoint", "mode"],
        min_fields: 3,
        max_fields: 4,
        decode: decode_wcv,
    },
    SupportedSentence {
        sentence_type: "ZTG",
        absent_cases: &["time", "time_remaining", "destination"],
        min_fields: 3,
        max_fields: 3,
        decode: decode_ztg,
    },
    SupportedSentence {
        sentence_type: "AAM",
        absent_cases: &["arrival_circle", "perpendicular", "radius", "waypoint"],
        min_fields: 5,
        max_fields: 5,
        decode: decode_aam,
    },
    SupportedSentence {
        sentence_type: "MDA",
        absent_cases: &[
            "pressure",
            "air_temperature",
            "water_temperature",
            "relative_humidity",
            "absolute_humidity",
            "dew_point",
            "wind_direction_true",
            "wind_direction_magnetic",
            "wind_speed",
        ],
        min_fields: 20,
        max_fields: 20,
        decode: decode_mda,
    },
    SupportedSentence {
        sentence_type: "MTA",
        absent_cases: &["temperature"],
        min_fields: 2,
        max_fields: 2,
        decode: decode_mta,
    },
    SupportedSentence {
        sentence_type: "VWT",
        absent_cases: &["angle", "speed"],
        min_fields: 8,
        max_fields: 8,
        decode: decode_vwt,
    },
    SupportedSentence {
        sentence_type: "BWW",
        absent_cases: &["bearing_true", "bearing_magnetic", "destination", "origin"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_bww,
    },
    SupportedSentence {
        sentence_type: "WNC",
        absent_cases: &["distance", "destination", "origin"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_wnc,
    },
    SupportedSentence {
        sentence_type: "WDC",
        absent_cases: &["distance", "waypoint"],
        min_fields: 3,
        max_fields: 3,
        decode: decode_wdc,
    },
    SupportedSentence {
        sentence_type: "WDR",
        absent_cases: &["distance", "waypoint"],
        min_fields: 3,
        max_fields: 3,
        decode: decode_wdr,
    },
    SupportedSentence {
        sentence_type: "WFM",
        absent_cases: &["following_route"],
        min_fields: 1,
        max_fields: 1,
        decode: decode_wfm,
    },
    SupportedSentence {
        sentence_type: "VDR",
        absent_cases: &["set_true", "set_magnetic", "drift"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_vdr,
    },
    SupportedSentence {
        sentence_type: "GSV",
        absent_cases: &[
            "satellites_in_view",
            "satellite_id",
            "elevation",
            "azimuth",
            "snr",
            "signal_id",
        ],
        min_fields: 3,
        max_fields: 3 + 4 * MAX_GSV_BLOCKS + 1,
        decode: decode_gsv,
    },
    SupportedSentence {
        sentence_type: "RTE",
        absent_cases: &["mode", "route_id"],
        min_fields: 4,
        max_fields: MAX_LIST_FIELDS,
        decode: decode_rte,
    },
    SupportedSentence {
        sentence_type: "R00",
        absent_cases: &[],
        min_fields: 1,
        max_fields: MAX_LIST_FIELDS,
        decode: decode_r00,
    },
    SupportedSentence {
        sentence_type: "XDR",
        absent_cases: &["type", "value", "unit", "name"],
        min_fields: 4,
        max_fields: MAX_XDR_FIELDS,
        decode: decode_xdr,
    },
    SupportedSentence {
        sentence_type: "VDM",
        absent_cases: &["sequence", "channel"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_vdm,
    },
    SupportedSentence {
        sentence_type: "VDO",
        absent_cases: &["sequence", "channel"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_vdo,
    },
    SupportedSentence {
        sentence_type: "TXT",
        absent_cases: &["text_id", "text"],
        min_fields: 4,
        max_fields: 123,
        decode: decode_txt,
    },
    SupportedSentence {
        sentence_type: "ALR",
        absent_cases: &["time", "alarm", "condition", "acknowledge", "text"],
        min_fields: 5,
        max_fields: 5,
        decode: decode_alr,
    },
    SupportedSentence {
        sentence_type: "ACK",
        absent_cases: &["alarm"],
        min_fields: 1,
        max_fields: 1,
        decode: decode_ack,
    },
    SupportedSentence {
        sentence_type: "DSC",
        absent_cases: &[
            "format",
            "address",
            "category",
            "first",
            "second",
            "position",
            "time",
            "distress_mmsi",
            "nature",
            "end",
        ],
        min_fields: 1,
        max_fields: 11,
        decode: decode_dsc,
    },
    SupportedSentence {
        sentence_type: "DSE",
        absent_cases: &["flag", "address"],
        min_fields: 4,
        max_fields: 20,
        decode: decode_dse,
    },
    // SPEC-0118.
    SupportedSentence {
        sentence_type: "DTM",
        absent_cases: &[
            "local_datum",
            "subdivision",
            "latitude_offset",
            "longitude_offset",
            "altitude_offset",
            "reference_datum",
        ],
        min_fields: 2,
        max_fields: 8,
        decode: decode_dtm,
    },
    SupportedSentence {
        sentence_type: "VBW",
        absent_cases: &[
            "water_longitudinal",
            "water_transverse",
            "ground_longitudinal",
            "ground_transverse",
            "stern_water_transverse",
            "stern_ground_transverse",
        ],
        min_fields: 6,
        max_fields: 10,
        decode: decode_vbw,
    },
    SupportedSentence {
        sentence_type: "TTM",
        absent_cases: &[
            "number",
            "distance",
            "bearing",
            "speed",
            "course",
            "cpa",
            "time_to_cpa",
            "name",
            "status",
            "time",
            "acquisition",
        ],
        min_fields: 13,
        max_fields: 15,
        decode: decode_ttm,
    },
    SupportedSentence {
        sentence_type: "TLL",
        absent_cases: &["number", "position", "name", "time", "status"],
        min_fields: 9,
        max_fields: 9,
        decode: decode_tll,
    },
    SupportedSentence {
        sentence_type: "TLB",
        absent_cases: &["number", "label"],
        min_fields: 2,
        max_fields: MAX_LIST_FIELDS,
        decode: decode_tlb,
    },
    SupportedSentence {
        sentence_type: "ALF",
        absent_cases: &[
            "total",
            "number",
            "message_id",
            "time",
            "category",
            "priority",
            "state",
            "manufacturer",
            "identifier",
            "instance",
            "revision",
            "escalation",
            "text",
        ],
        min_fields: 13,
        max_fields: MAX_LIST_FIELDS,
        decode: decode_alf,
    },
    SupportedSentence {
        sentence_type: "ALC",
        absent_cases: &[
            "total",
            "number",
            "message_id",
            "manufacturer",
            "identifier",
            "instance",
            "revision",
        ],
        min_fields: 4,
        max_fields: MAX_LIST_FIELDS,
        decode: decode_alc,
    },
    SupportedSentence {
        sentence_type: "ARC",
        absent_cases: &["time", "manufacturer", "identifier", "instance", "command"],
        min_fields: 5,
        max_fields: 5,
        decode: decode_arc,
    },
    SupportedSentence {
        sentence_type: "ACN",
        absent_cases: &[
            "time",
            "manufacturer",
            "identifier",
            "instance",
            "command",
            "status_flag",
        ],
        min_fields: 6,
        max_fields: 6,
        decode: decode_acn,
    },
    SupportedSentence {
        sentence_type: "ALA",
        absent_cases: &[
            "time",
            "system",
            "subsystem",
            "instance",
            "type",
            "condition",
            "acknowledge_state",
            "message",
        ],
        min_fields: 8,
        max_fields: MAX_LIST_FIELDS,
        decode: decode_ala,
    },
    SupportedSentence {
        sentence_type: "HSC",
        absent_cases: &["heading_true", "heading_magnetic"],
        min_fields: 4,
        max_fields: 4,
        decode: decode_hsc,
    },
    SupportedSentence {
        sentence_type: "VPW",
        absent_cases: &["speed"],
        min_fields: 4,
        max_fields: 4,
        decode: decode_vpw,
    },
    SupportedSentence {
        sentence_type: "RSD",
        absent_cases: &[
            "origin1_range",
            "origin1_bearing",
            "marker1",
            "line1",
            "origin2_range",
            "origin2_bearing",
            "marker2",
            "line2",
            "cursor_range",
            "cursor_bearing",
            "range_scale",
            "orientation",
        ],
        min_fields: 13,
        max_fields: 13,
        decode: decode_rsd,
    },
    SupportedSentence {
        sentence_type: "MSK",
        absent_cases: &[
            "frequency",
            "frequency_mode",
            "bit_rate",
            "bit_rate_mode",
            "status_interval",
        ],
        min_fields: 5,
        max_fields: 5,
        decode: decode_msk,
    },
    SupportedSentence {
        sentence_type: "MSS",
        absent_cases: &["signal_strength", "snr", "frequency", "bit_rate", "channel"],
        min_fields: 4,
        max_fields: 5,
        decode: decode_mss,
    },
    SupportedSentence {
        sentence_type: "ALM",
        absent_cases: &[
            "total",
            "number",
            "satellite",
            "week",
            "health",
            "eccentricity",
            "reference_time",
            "inclination",
            "ascension_rate",
            "sqrt_semi_major_axis",
            "argument_of_perigee",
            "ascension_node",
            "mean_anomaly",
            "clock_f0",
            "clock_f1",
        ],
        min_fields: 15,
        max_fields: 15,
        decode: decode_alm,
    },
    SupportedSentence {
        sentence_type: "STN",
        absent_cases: &["number"],
        min_fields: 1,
        max_fields: 1,
        decode: decode_stn,
    },
    SupportedSentence {
        sentence_type: "FSI",
        absent_cases: &["transmit", "receive", "mode", "power"],
        min_fields: 4,
        max_fields: 4,
        decode: decode_fsi,
    },
    SupportedSentence {
        sentence_type: "SFI",
        absent_cases: &["total", "number", "frequency", "mode"],
        min_fields: 4,
        max_fields: MAX_LIST_FIELDS,
        decode: decode_sfi,
    },
    SupportedSentence {
        sentence_type: "APA",
        absent_cases: &[
            "cross_track",
            "arrival_circle_entered",
            "perpendicular_passed",
            "bearing_origin_to_destination",
            "destination",
        ],
        min_fields: 10,
        max_fields: 12,
        decode: decode_apa,
    },
    SupportedSentence {
        sentence_type: "BEC",
        absent_cases: &[
            "time",
            "position",
            "bearing_true",
            "bearing_magnetic",
            "distance",
            "waypoint",
        ],
        min_fields: 12,
        max_fields: 13,
        decode: decode_bec,
    },
    SupportedSentence {
        sentence_type: "XTR",
        absent_cases: &["cross_track"],
        min_fields: 3,
        max_fields: 3,
        decode: decode_xtr,
    },
    SupportedSentence {
        sentence_type: "ZFO",
        absent_cases: &["time", "elapsed", "origin"],
        min_fields: 3,
        max_fields: 3,
        decode: decode_zfo,
    },
    SupportedSentence {
        sentence_type: "GTD",
        absent_cases: &["time_differences"],
        min_fields: 5,
        max_fields: 5,
        decode: decode_gtd,
    },
    SupportedSentence {
        sentence_type: "RMA",
        absent_cases: &[
            "position",
            "time_difference_a",
            "time_difference_b",
            "speed_over_ground",
            "course_over_ground",
            "magnetic_variation",
        ],
        min_fields: 11,
        max_fields: 12,
        decode: decode_rma,
    },
    SupportedSentence {
        sentence_type: "TRF",
        absent_cases: &[
            "time",
            "date",
            "position",
            "elevation",
            "iterations",
            "doppler_intervals",
            "update_distance",
            "satellite",
        ],
        min_fields: 12,
        max_fields: 12,
        decode: decode_trf,
    },
    SupportedSentence {
        sentence_type: "HFB",
        absent_cases: &["footrope", "bottom"],
        min_fields: 4,
        max_fields: 4,
        decode: decode_hfb,
    },
    SupportedSentence {
        sentence_type: "ITS",
        absent_cases: &["distance"],
        min_fields: 2,
        max_fields: 2,
        decode: decode_its,
    },
    SupportedSentence {
        sentence_type: "TDS",
        absent_cases: &["distance"],
        min_fields: 2,
        max_fields: 2,
        decode: decode_tds,
    },
    SupportedSentence {
        sentence_type: "TFI",
        absent_cases: &["first", "second", "third"],
        min_fields: 3,
        max_fields: 3,
        decode: decode_tfi,
    },
    SupportedSentence {
        sentence_type: "TPC",
        absent_cases: &["across", "along", "depth"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_tpc,
    },
    SupportedSentence {
        sentence_type: "TPR",
        absent_cases: &["range", "bearing", "depth"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_tpr,
    },
    SupportedSentence {
        sentence_type: "TPT",
        absent_cases: &["range", "bearing", "depth"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_tpt,
    },
    SupportedSentence {
        sentence_type: "GLC",
        absent_cases: &[
            "repetition_interval",
            "master_arrival",
            "master_status",
            "differences",
        ],
        min_fields: 13,
        max_fields: 13,
        decode: decode_glc,
    },
    SupportedSentence {
        sentence_type: "LCD",
        absent_cases: &[
            "repetition_interval",
            "master_snr",
            "master_ecd",
            "stations",
        ],
        min_fields: 13,
        max_fields: 13,
        decode: decode_lcd,
    },
    SupportedSentence {
        sentence_type: "OLN",
        absent_cases: &["pairs"],
        min_fields: 9,
        max_fields: 9,
        decode: decode_oln,
    },
    SupportedSentence {
        sentence_type: "DCN",
        absent_cases: &["chain", "lines", "uncertainty", "basis"],
        min_fields: 16,
        max_fields: 16,
        decode: decode_dcn,
    },
    SupportedSentence {
        sentence_type: "GXA",
        absent_cases: &["time", "position", "waypoint", "satellite"],
        min_fields: 7,
        max_fields: 7,
        decode: decode_gxa,
    },
];

/// A proprietary sentence the decoder knows (SPEC-0018, Decision 1): `P`, the manufacturer's three
/// letters and its own type, as the part of the address after the `P`.
#[derive(Debug, Clone, Copy)]
pub struct SupportedProprietary {
    /// `GRMZ` for `PGRMZ`, and `FEC,GPatt` where the first field names the message.
    pub sentence_type: &'static str,
    /// The fields that may be empty, each by name (as for [`SupportedSentence`]).
    pub absent_cases: &'static [&'static str],
    /// Fewest fields.
    min_fields: usize,
    /// Most fields.
    max_fields: usize,
    decode: fn(&[&str]) -> Result<Sentence, ParseError>,
}

/// The proprietary sentences that are decoded; every other `P` sentence is `Unsupported`.
pub const PROPRIETARY: &[SupportedProprietary] = &[
    SupportedProprietary {
        sentence_type: "GRME",
        absent_cases: &["horizontal", "vertical", "spherical"],
        min_fields: 6,
        max_fields: 6,
        decode: decode_pgrme,
    },
    SupportedProprietary {
        sentence_type: "GRMZ",
        absent_cases: &["altitude", "fix"],
        min_fields: 3,
        max_fields: 3,
        decode: decode_pgrmz,
    },
    SupportedProprietary {
        sentence_type: "ASHR",
        absent_cases: &[
            "time",
            "heading",
            "roll",
            "pitch",
            "heave",
            "roll_accuracy",
            "pitch_accuracy",
            "heading_accuracy",
            "aiding",
            "imu",
        ],
        min_fields: 11,
        max_fields: 11,
        decode: decode_pashr,
    },
    SupportedProprietary {
        sentence_type: "GRMM",
        absent_cases: &["datum"],
        min_fields: 1,
        max_fields: 1,
        decode: decode_pgrmm,
    },
    SupportedProprietary {
        sentence_type: "NKEP,01",
        absent_cases: &["target_speed"],
        min_fields: 5,
        max_fields: 5,
        decode: decode_pnkep01,
    },
    SupportedProprietary {
        sentence_type: "NKEP,02",
        absent_cases: &["next_tack_course"],
        min_fields: 2,
        max_fields: 2,
        decode: decode_pnkep02,
    },
    SupportedProprietary {
        sentence_type: "NKEP,03",
        absent_cases: &[
            "optimum_angle",
            "upwind_performance",
            "downwind_performance",
        ],
        min_fields: 4,
        max_fields: 4,
        decode: decode_pnkep03,
    },
    SupportedProprietary {
        sentence_type: "RDID",
        absent_cases: &["pitch", "roll", "heading"],
        min_fields: 3,
        max_fields: 3,
        decode: decode_prdid,
    },
    SupportedProprietary {
        sentence_type: "HTRO",
        absent_cases: &["pitch", "roll"],
        min_fields: 4,
        max_fields: 4,
        decode: decode_phtro,
    },
    SupportedProprietary {
        sentence_type: "SKPDPT",
        absent_cases: &[
            "depth",
            "offset",
            "range",
            "echo_strength",
            "channel",
            "location",
        ],
        min_fields: 6,
        max_fields: 6,
        decode: decode_pskpdpt,
    },
    SupportedProprietary {
        sentence_type: "SXN,20",
        absent_cases: &[
            "position_quality",
            "height_quality",
            "heading_quality",
            "attitude_quality",
        ],
        min_fields: 5,
        max_fields: 5,
        decode: decode_psxn20,
    },
    SupportedProprietary {
        sentence_type: "SXN,23",
        absent_cases: &["roll", "pitch", "heading", "heave"],
        min_fields: 5,
        max_fields: 5,
        decode: decode_psxn23,
    },
    SupportedProprietary {
        sentence_type: "TNL,AVR",
        absent_cases: &[
            "time",
            "yaw",
            "tilt",
            "roll",
            "baseline",
            "quality",
            "pdop",
            "satellites",
        ],
        min_fields: 12,
        max_fields: 12,
        decode: decode_ptnlavr,
    },
    SupportedProprietary {
        sentence_type: "FEC,GPatt",
        absent_cases: &["heading", "pitch", "roll"],
        min_fields: 4,
        max_fields: 4,
        decode: decode_pfecatt,
    },
    SupportedProprietary {
        sentence_type: "FEC,GPhve",
        absent_cases: &["heave"],
        min_fields: 3,
        max_fields: 3,
        decode: decode_pfechve,
    },
];

/// Most fields of an XDR: what a sentence of `MAX_SENTENCE_LEN` characters holds with every group
/// made of four empty fields (SPEC-0017, Decision 5): `$`, a five-character address, a comma in
/// front of each field, `*` and the checksum.
const MAX_XDR_FIELDS: usize = (MAX_SENTENCE_LEN - 4 - 5) / 4 * 4;

/// Most satellite blocks in one GSV sentence (SPEC-0016, Decision 5).
const MAX_GSV_BLOCKS: usize = 12;

/// Most fields of a list sentence (RTE, R00): what a sentence of `MAX_SENTENCE_LEN` characters
/// holds with a one-character entry in every field (SPEC-0016, Decision 6). The sentence is
/// `$`, a five-character address, the fields each with its comma, `*` and the checksum.
const MAX_LIST_FIELDS: usize = (MAX_SENTENCE_LEN - 4 - 5) / 2;

/// Decodes one sentence: applies the SPEC-0002 framing and checksum check, then the fields.
///
/// Pure: no I/O, no clock, no state. Never panics, whatever the input.
pub fn parse(sentence: &str) -> Result<Sentence, ParseError> {
    let body = super::validate(sentence).map_err(ParseError::Sentence)?;
    let (address, fields) = match body.split_once(',') {
        Some((address, rest)) => (address, rest.split(',').collect()),
        None => (body, Vec::new()),
    };
    if !address
        .bytes()
        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return Err(ParseError::InvalidAddress);
    }

    // SeaTalk datagrams, whose addresses are of no other sentence (SPEC-0215).
    if address == "STALK" || address == "PSMDST" {
        return seatalk::decode(&fields);
    }

    // A proprietary sentence: `P`, a three-character manufacturer code, then the manufacturer's own
    // text. It is never decoded, so it is reported whole.
    if let Some(rest) = address.strip_prefix('P') {
        if rest.len() < 3 {
            return Err(ParseError::InvalidAddress);
        }
        let found = PROPRIETARY.iter().find(|entry| {
            // Some entries also name the first field (SPEC-0125).
            match entry.sentence_type.split_once(',') {
                Some((maker, message)) => maker == rest && fields.first() == Some(&message),
                None => entry.sentence_type == rest,
            }
        });
        let Some(entry) = found else {
            return Ok(Sentence::Unsupported(Unsupported {
                talker: "P".to_string(),
                sentence_type: rest.to_string(),
            }));
        };
        // Ashtech uses one address for several messages; all but the attitude name theirs first.
        let another_message = rest == "ASHR"
            && fields.first().is_some_and(|name| {
                !name.is_empty() && name.bytes().all(|b| b.is_ascii_uppercase())
            });
        if another_message {
            return Ok(Sentence::Unsupported(Unsupported {
                talker: "P".to_string(),
                sentence_type: rest.to_string(),
            }));
        }
        if fields.len() < entry.min_fields || fields.len() > entry.max_fields {
            return Err(ParseError::FieldCount {
                found: fields.len(),
            });
        }
        return (entry.decode)(&fields);
    }

    // A standard sentence: a two-letter talker, then the sentence type.
    let (Some(talker_text), Some(sentence_type)) = (address.get(..2), address.get(2..)) else {
        return Err(ParseError::InvalidAddress);
    };
    let Some(talker) = Talker::from_text(talker_text) else {
        return Err(ParseError::InvalidAddress);
    };
    if sentence_type.len() < 3 {
        return Err(ParseError::InvalidAddress);
    }

    let Some(entry) = SUPPORTED
        .iter()
        .find(|entry| entry.sentence_type == sentence_type)
    else {
        return Ok(Sentence::Unsupported(Unsupported {
            talker: talker_text.to_string(),
            sentence_type: sentence_type.to_string(),
        }));
    };
    if fields.len() < entry.min_fields || fields.len() > entry.max_fields {
        return Err(ParseError::FieldCount {
            found: fields.len(),
        });
    }
    (entry.decode)(talker, &fields)
}

// --- Shared field decoders --------------------------------------------------------------------
//
// Every one treats an empty field as absent (`None`), never as zero, and rejects what it cannot
// read or what is out of range. None clamps.

/// Metres per second in one knot.
pub(crate) const KNOT: f64 = 1852.0 / 3600.0;
/// Knots in one kilometre per hour, for the VTG consistency check.
const KNOTS_PER_KMH: f64 = 1.0 / 1.852;
/// Metres in one foot.
const FOOT: f64 = 0.3048;
/// Metres in one fathom.
const FATHOM: f64 = 1.8288;
/// VTG's two speeds may differ by this many knots before the sentence is rejected.
const SPEED_TOLERANCE_KNOTS: f64 = 0.1;

/// Field `index`, or the empty string if the sentence has no such field.
fn at<'a>(fields: &[&'a str], index: usize) -> &'a str {
    fields.get(index).copied().unwrap_or("")
}

/// A plain decimal number: digits, a decimal point and a sign, no exponent, never `nan` or `inf`.
fn number(text: &str, field: Field) -> Result<Option<f64>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if !text
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+'))
    {
        return Err(ParseError::InvalidNumber(field));
    }
    match text.parse::<f64>() {
        // `+ 0.0` turns a negative zero into zero.
        Ok(value) if value.is_finite() => Ok(Some(value + 0.0)),
        _ => Err(ParseError::InvalidNumber(field)),
    }
}

/// A number that must not be below zero.
fn non_negative(text: &str, field: Field) -> Result<Option<f64>, ParseError> {
    match number(text, field)? {
        Some(value) if value < 0.0 => Err(ParseError::OutOfRange(field)),
        other => Ok(other),
    }
}

/// A number from zero to `max` inclusive.
fn up_to(text: &str, field: Field, max: f64) -> Result<Option<f64>, ParseError> {
    match number(text, field)? {
        Some(value) if value > max || value < 0.0 => Err(ParseError::OutOfRange(field)),
        other => Ok(other),
    }
}

/// A whole number from `min` to `max`; empty is absent.
fn whole(text: &str, field: Field, min: u32, max: u32) -> Result<Option<u32>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::InvalidNumber(field));
    }
    match text.parse::<u32>() {
        Ok(value) if (min..=max).contains(&value) => Ok(Some(value)),
        _ => Err(ParseError::OutOfRange(field)),
    }
}

/// [`whole`] for a range that fits a byte.
fn whole_u8(text: &str, field: Field, min: u8, max: u8) -> Result<Option<u8>, ParseError> {
    let value = whole(text, field, u32::from(min), u32::from(max))?;
    // In range, so the conversion cannot fail.
    Ok(value.and_then(|v| u8::try_from(v).ok()))
}

/// A non-negative whole number that fits a byte (fix quality, satellite count).
fn small_integer(text: &str, field: Field) -> Result<Option<u8>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::InvalidNumber(field));
    }
    text.parse::<u8>()
        .map(Some)
        .map_err(|_| ParseError::OutOfRange(field))
}

/// An angle in degrees, 0 to 360 inclusive; 360 is north, so it becomes 0.
fn angle(text: &str, field: Field) -> Result<Option<Angle>, ParseError> {
    Ok(up_to(text, field, 360.0)?.map(|degrees| {
        let degrees = if degrees >= 360.0 { 0.0 } else { degrees };
        Angle::from_degrees(degrees)
    }))
}

/// The orientation of a GST error ellipse. Some receivers count it from -180 degrees, so a
/// negative one is the same axis from the other side (SPEC-0011).
fn orientation(text: &str) -> Result<Option<Angle>, ParseError> {
    match number(text, Field::Orientation)? {
        Some(degrees) if !(-360.0..=360.0).contains(&degrees) => {
            Err(ParseError::OutOfRange(Field::Orientation))
        }
        Some(degrees) => Ok(Some(Angle::from_degrees(degrees.rem_euclid(360.0)))),
        None => Ok(None),
    }
}

/// Checks a unit or reference letter. A letter that is present must be the expected one; a missing
/// letter is an error only when the value it belongs to is present.
fn unit(value: &str, letter: &str, expected: &str, field: Field) -> Result<(), ParseError> {
    let wrong = if letter.is_empty() {
        !value.is_empty()
    } else {
        letter != expected
    };
    if wrong {
        Err(ParseError::InvalidUnit(field))
    } else {
        Ok(())
    }
}

/// What differs between latitude and longitude.
struct Axis {
    field: Field,
    /// Digits of whole degrees: 2 for latitude, 3 for longitude.
    degree_digits: usize,
    max_degrees: f64,
    positive: &'static str,
    negative: &'static str,
}

const LATITUDE: Axis = Axis {
    field: Field::Latitude,
    degree_digits: 2,
    max_degrees: 90.0,
    positive: "N",
    negative: "S",
};

const LONGITUDE: Axis = Axis {
    field: Field::Longitude,
    degree_digits: 3,
    max_degrees: 180.0,
    positive: "E",
    negative: "W",
};

/// Degrees and decimal minutes (`ddmm.mmm`, `dddmm.mmm`) and a hemisphere letter, as signed degrees.
///
/// An empty value is absent whatever the letter says. A value needs its letter.
fn coordinate(value: &str, hemisphere: &str, axis: &Axis) -> Result<Option<f64>, ParseError> {
    let field = axis.field;
    if number(value, field)?.is_none() {
        return Ok(None);
    }
    let whole_digits = value.split_once('.').map_or(value, |(whole, _)| whole);
    if whole_digits.len() != axis.degree_digits + 2
        || !whole_digits.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(ParseError::InvalidNumber(field));
    }
    let degrees = value
        .get(..axis.degree_digits)
        .and_then(|text| text.parse::<f64>().ok());
    let minutes = value
        .get(axis.degree_digits..)
        .and_then(|text| text.parse::<f64>().ok());
    let (Some(degrees), Some(minutes)) = (degrees, minutes) else {
        return Err(ParseError::InvalidNumber(field));
    };
    let sign = if hemisphere == axis.positive {
        1.0
    } else if hemisphere == axis.negative {
        -1.0
    } else {
        return Err(ParseError::InvalidHemisphere(field));
    };
    let total = degrees + minutes / 60.0;
    if minutes >= 60.0 || total > axis.max_degrees {
        return Err(ParseError::OutOfRange(field));
    }
    Ok(Some(sign * total))
}

/// A position from the four fields; absent if either coordinate is absent.
fn position(
    latitude: &str,
    north_south: &str,
    longitude: &str,
    east_west: &str,
) -> Result<Option<Position>, ParseError> {
    let latitude = coordinate(latitude, north_south, &LATITUDE)?;
    let longitude = coordinate(longitude, east_west, &LONGITUDE)?;
    match (latitude, longitude) {
        (Some(latitude), Some(longitude)) => Position::from_degrees(latitude, longitude)
            .map(Some)
            // Both were range-checked, so this is not reachable; report rather than panic.
            .map_err(|_| ParseError::OutOfRange(Field::Latitude)),
        _ => Ok(None),
    }
}

/// `hhmmss` or `hhmmss.ss`: digits only, hour below 24, minute and second below 60.
fn time(text: &str) -> Result<Option<UtcTime>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (text, None),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.len() != 6 || !digits(whole) || fraction.is_some_and(|f| f.is_empty() || !digits(f)) {
        return Err(ParseError::InvalidTime);
    }
    let part = |range: std::ops::Range<usize>| whole.get(range).and_then(|t| t.parse::<u8>().ok());
    let seconds = text.get(4..).and_then(|t| t.parse::<f64>().ok());
    let (Some(hour), Some(minute), Some(second)) = (part(0..2), part(2..4), seconds) else {
        return Err(ParseError::InvalidTime);
    };
    if hour > 23 || minute > 59 || !(0.0..60.0).contains(&second) {
        return Err(ParseError::InvalidTime);
    }
    Ok(Some(UtcTime {
        hour,
        minute,
        second,
    }))
}

/// `ddmmyy`; years 80 to 99 are 1980 to 1999 and 00 to 79 are 2000 to 2079 (the GPS epoch).
fn date(text: &str) -> Result<Option<Date>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::InvalidDate);
    }
    let part = |range: std::ops::Range<usize>| text.get(range).and_then(|t| t.parse::<u16>().ok());
    let (Some(day), Some(month), Some(two_digit_year)) = (part(0..2), part(2..4), part(4..6))
    else {
        return Err(ParseError::InvalidDate);
    };
    let year = if two_digit_year >= 80 {
        1900 + two_digit_year
    } else {
        2000 + two_digit_year
    };
    calendar_date(day, month, year).map(Some)
}

/// A date that exists in the Gregorian calendar.
fn calendar_date(day: u16, month: u16, year: u16) -> Result<Date, ParseError> {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return Err(ParseError::InvalidDate),
    };
    if day == 0 || day > days_in_month {
        return Err(ParseError::InvalidDate);
    }
    // `day` and `month` are at most 31 and 12 here.
    match (u8::try_from(day), u8::try_from(month)) {
        (Ok(day), Ok(month)) => Ok(Date { year, month, day }),
        _ => Err(ParseError::InvalidDate),
    }
}

// --- Sentence decoders ------------------------------------------------------------------------
//
// Field numbers are the standard's, counted from zero after the address.

/// RMC: time, status, latitude, N/S, longitude, E/W, speed (kn), course, date, variation, E/W.
///
/// Valid only with status `A` and a mode that is empty (or missing) or a live fix (`A`, `D`, `F`,
/// `P`, `R`). Anything else, including an empty or unknown status and the modes `N`, `E`, `M` and
/// `S`, is void: when the sender does not say the data is good, it is not used. A void sentence
/// keeps its time and date and its other fields are not read. The navigation status is decoded
/// only for a valid sentence and never makes it void.
fn decode_rmc(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let time = time(at(f, 0))?;
    let date = date(at(f, 8))?;
    // Valid only with status `A` and a mode that is empty (or missing, before NMEA 2.3) or says
    // the data is good (SPEC-0008). Otherwise void, and nothing but time and date is read.
    // Some receivers leave the direction of a zero variation out altogether, so that the mode
    // letter stands where the direction belongs (SPEC-0005). `E` there is read as east: it is how
    // every RMC from before NMEA 2.3 with no variation ends.
    let direction_left_out = f.len() == 11
        && at(f, 9).parse::<f64>().is_ok_and(|value| value == 0.0)
        && matches!(at(f, 10), "A" | "D" | "F" | "P" | "R" | "M" | "S" | "N");
    let mode = optional_mode(at(f, if direction_left_out { 10 } else { 11 }));
    let status = if at(f, 1) == "A" && mode.is_some() {
        Validity::Valid(RmcData {
            position: position(at(f, 2), at(f, 3), at(f, 4), at(f, 5))?,
            speed_over_ground: non_negative(at(f, 6), Field::Speed)?.map(|knots| knots * KNOT),
            course_over_ground: angle(at(f, 7), Field::Course)?,
            magnetic_variation: if direction_left_out || is_unknown_variation(at(f, 9)) {
                None
            } else {
                variation(at(f, 9), at(f, 10))?
            },
            mode: mode.flatten(),
            navigation_status: navigation_status(at(f, 12))?,
        })
    } else {
        Validity::Void
    };
    Ok(Sentence::Rmc(Rmc {
        talker,
        time,
        date,
        status,
    }))
}

/// Magnetic variation in degrees from 0 to 180 and `E` or `W`; east is positive.
fn variation(value: &str, hemisphere: &str) -> Result<Option<Angle>, ParseError> {
    east_west_angle(value, hemisphere, Field::MagneticVariation)
}

/// What some receivers send in an RMC for a variation they do not know (SPEC-0005).
fn is_unknown_variation(value: &str) -> bool {
    value.parse::<f64>().is_ok_and(|degrees| degrees == 999.9)
}

/// An angle from 0 to 180 degrees with `E` or `W` (variation, deviation); east is positive. An
/// empty value is absent whatever the letter says. A value needs its letter.
fn east_west_angle(
    value: &str,
    hemisphere: &str,
    field: Field,
) -> Result<Option<Angle>, ParseError> {
    let Some(degrees) = up_to(value, field, 180.0)? else {
        return Ok(None);
    };
    match hemisphere {
        "E" => Ok(Some(Angle::from_degrees(degrees))),
        // `+ 0.0` turns a negative zero (west of zero) into zero.
        "W" => Ok(Some(Angle::from_degrees(-degrees + 0.0))),
        _ => Err(ParseError::InvalidHemisphere(field)),
    }
}

/// GGA: time, latitude, N/S, longitude, E/W, quality, satellites, HDOP, altitude, M, geoid
/// separation, M, age of differential data, differential station.
///
/// With quality 0 (no fix) the position is absent and its fields are not read.
///
/// Some receivers leave out the station (13 fields) and some add a value of their own after it
/// (15), which is not read.
fn decode_gga(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let time = time(at(f, 0))?;
    let quality = small_integer(at(f, 5), Field::Quality)?.map(|n| match n {
        0 => FixQuality::NoFix,
        1 => FixQuality::Gps,
        2 => FixQuality::Differential,
        4 => FixQuality::RtkFixed,
        5 => FixQuality::RtkFloat,
        6 => FixQuality::Estimated,
        7 => FixQuality::Manual,
        8 => FixQuality::Simulation,
        other => FixQuality::Other(other),
    });
    let position = if quality == Some(FixQuality::NoFix) {
        None
    } else {
        position(at(f, 1), at(f, 2), at(f, 3), at(f, 4))?
    };
    let satellites = small_integer(at(f, 6), Field::Satellites)?;
    let hdop = non_negative(at(f, 7), Field::Hdop)?;
    unit(at(f, 8), at(f, 9), "M", Field::Altitude)?;
    let altitude = number(at(f, 8), Field::Altitude)?;
    unit(at(f, 10), at(f, 11), "M", Field::GeoidSeparation)?;
    let geoid_separation = number(at(f, 10), Field::GeoidSeparation)?;
    Ok(Sentence::Gga(Gga {
        talker,
        time,
        position,
        quality,
        satellites,
        hdop,
        altitude,
        geoid_separation,
        // A GGA is the first choice for the position: it is not lost for these two.
        differential_age: non_negative(at(f, 12), Field::DifferentialAge)
            .ok()
            .flatten(),
        differential_station: station_id(at(f, 13)).ok().flatten(),
    }))
}

/// VTG: true course, T, magnetic course, M, speed (kn), N, speed (km/h), K, mode.
///
/// Speed comes from the knots field, else the km/h field; when both are present and differ by
/// more than 0.1 kn the sentence is rejected. A mode that is not a live fix (`N`, `E`, `M`, `S`, an
/// unknown letter) is void and its other fields are not read; an empty or missing mode is valid.
fn decode_vtg(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    // Void unless the mode is empty (or missing, before NMEA 2.3) or says the fix is live
    // (SPEC-0008); then nothing else is read.
    let Some(mode) = optional_mode(at(f, 8)) else {
        return Ok(Sentence::Vtg(Vtg {
            talker,
            status: Validity::Void,
        }));
    };
    unit(at(f, 0), at(f, 1), "T", Field::Course)?;
    unit(at(f, 2), at(f, 3), "M", Field::MagneticCourse)?;
    unit(at(f, 4), at(f, 5), "N", Field::Speed)?;
    unit(at(f, 6), at(f, 7), "K", Field::Speed)?;
    let course_true = angle(at(f, 0), Field::Course)?;
    let course_magnetic = angle(at(f, 2), Field::MagneticCourse)?;
    let knots = non_negative(at(f, 4), Field::Speed)?;
    let kmh = non_negative(at(f, 6), Field::Speed)?;
    if let (Some(knots), Some(kmh)) = (knots, kmh)
        && (knots - kmh * KNOTS_PER_KMH).abs() > SPEED_TOLERANCE_KNOTS
    {
        return Err(ParseError::InconsistentSpeed);
    }
    let speed_over_ground = match (knots, kmh) {
        (Some(knots), _) => Some(knots * KNOT),
        (None, Some(kmh)) => Some(kmh / 3.6),
        (None, None) => None,
    };
    Ok(Sentence::Vtg(Vtg {
        talker,
        status: Validity::Valid(VtgData {
            course_true,
            course_magnetic,
            speed_over_ground,
            mode,
        }),
    }))
}

/// HDT: true heading, T.
fn decode_hdt(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 0), at(f, 1), "T", Field::Heading)?;
    Ok(Sentence::Hdt(Hdt {
        talker,
        heading: angle(at(f, 0), Field::Heading)?,
    }))
}

/// DPT: depth below the transducer (m), transducer offset (m), maximum range (ignored).
fn decode_dpt(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Dpt(Dpt {
        talker,
        depth: non_negative(at(f, 0), Field::Depth)?,
        offset: number(at(f, 1), Field::DepthOffset)?,
    }))
}

/// DBT: depth in feet, f, metres, M, fathoms, F. Metres win, else feet, else fathoms.
fn decode_dbt(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let depth = depth_in_three_units(f)?;
    Ok(Sentence::Dbt(Dbt { talker, depth }))
}

/// The depth of a DBT, DBK or DBS, which share one layout: metres win, else feet, else fathoms.
fn depth_in_three_units(f: &[&str]) -> Result<Option<f64>, ParseError> {
    unit(at(f, 0), at(f, 1), "f", Field::Depth)?;
    unit(at(f, 2), at(f, 3), "M", Field::Depth)?;
    unit(at(f, 4), at(f, 5), "F", Field::Depth)?;
    let feet = non_negative(at(f, 0), Field::Depth)?;
    let metres = non_negative(at(f, 2), Field::Depth)?;
    let fathoms = non_negative(at(f, 4), Field::Depth)?;
    Ok(metres
        .or(feet.map(|feet| feet * FOOT))
        .or(fathoms.map(|fathoms| fathoms * FATHOM)))
}

// --- SPEC-0007 decoders -----------------------------------------------------------------------
//
// The mode indicators decide whether the data is used, and they are kept: data is used only when
// the sender says it is valid, and a simulated or hand-typed value is never taken for a live one.

/// What a mode field holds: nothing, one character or more.
enum Letters {
    Empty,
    One(char),
    Many,
}

fn letters(text: &str) -> Letters {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (None, _) => Letters::Empty,
        (Some(letter), None) => Letters::One(letter),
        _ => Letters::Many,
    }
}

/// A position mode letter; `N` and any letter that is not a mode are kept as they are.
fn position_mode(letter: char) -> PositionMode {
    match letter {
        'A' => PositionMode::Autonomous,
        'D' => PositionMode::Differential,
        'E' => PositionMode::Estimated,
        'F' => PositionMode::RtkFloat,
        'M' => PositionMode::Manual,
        'P' => PositionMode::Precise,
        'R' => PositionMode::RtkInteger,
        'S' => PositionMode::Simulator,
        'N' => PositionMode::NotValid,
        other => PositionMode::Other(other),
    }
}

/// The mode field of an RMC or VTG (SPEC-0008): `Some(None)` when it is empty (or missing, before
/// NMEA 2.3), `Some(Some(mode))` for a mode that says the position is a live fix, and `None` for
/// anything else, which makes the sentence void: `N`, the simulator, manual and estimated modes,
/// a letter that is not a mode, and more than one character.
fn optional_mode(text: &str) -> Option<Option<PositionMode>> {
    match letters(text) {
        Letters::Empty => Some(None),
        Letters::One(letter) => {
            let mode = position_mode(letter);
            matches!(
                mode,
                PositionMode::Autonomous
                    | PositionMode::Differential
                    | PositionMode::RtkFloat
                    | PositionMode::Precise
                    | PositionMode::RtkInteger
            )
            .then_some(Some(mode))
        }
        Letters::Many => None,
    }
}

/// The NMEA 4.1 navigation status: `S`, `C`, `U` or `V`; empty is absent.
fn navigation_status(text: &str) -> Result<Option<NavigationStatus>, ParseError> {
    match text {
        "" => Ok(None),
        "S" => Ok(Some(NavigationStatus::Safe)),
        "C" => Ok(Some(NavigationStatus::Caution)),
        "U" => Ok(Some(NavigationStatus::Unsafe)),
        "V" => Ok(Some(NavigationStatus::NotValid)),
        _ => Err(ParseError::InvalidIndicator(Field::NavigationStatus)),
    }
}

/// Whether the sender says its position is good.
fn says_valid(mode: PositionMode) -> bool {
    !matches!(mode, PositionMode::NotValid | PositionMode::Other(_))
}

/// GLL: latitude, N/S, longitude, E/W, time, status, mode.
///
/// Valid only with status `A` and a mode that is empty (or missing, before NMEA 2.3) or one of the
/// letters that say the position is good. Otherwise void: the time is kept, nothing else is read.
fn decode_gll(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let time = time(at(f, 4))?;
    let void = Sentence::Gll(Gll {
        talker,
        time,
        status: Validity::Void,
    });
    if at(f, 5) != "A" {
        return Ok(void);
    }
    let mode = match letters(at(f, 6)) {
        Letters::Empty => None,
        Letters::One(letter) => Some(position_mode(letter)),
        Letters::Many => return Ok(void),
    };
    if mode.is_some_and(|mode| !says_valid(mode)) {
        return Ok(void);
    }
    Ok(Sentence::Gll(Gll {
        talker,
        time,
        status: Validity::Valid(GllData {
            position: position(at(f, 0), at(f, 1), at(f, 2), at(f, 3))?,
            mode,
        }),
    }))
}

/// GNS: time, latitude, N/S, longitude, E/W, modes, satellites, HDOP, altitude, geoid separation,
/// age of differential data, station ID, navigational status.
///
/// The mode field names one mode per constellation. The sentence is void when none of them says the
/// position is good (including an empty field); then nothing but the time is read.
fn decode_gns(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let time = time(at(f, 0))?;
    let mode_text = at(f, 5);
    if !mode_text.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(ParseError::InvalidIndicator(Field::Mode));
    }
    let modes: Vec<PositionMode> = mode_text.chars().map(position_mode).collect();
    if !modes.iter().copied().any(says_valid) {
        return Ok(Sentence::Gns(Gns {
            talker,
            time,
            status: Validity::Void,
        }));
    }
    let position = position(at(f, 1), at(f, 2), at(f, 3), at(f, 4))?;
    let satellites = small_integer(at(f, 6), Field::Satellites)?;
    let hdop = non_negative(at(f, 7), Field::Hdop)?;
    let altitude = number(at(f, 8), Field::Altitude)?;
    let geoid_separation = number(at(f, 9), Field::GeoidSeparation)?;
    let differential_age = non_negative(at(f, 10), Field::DifferentialAge)?;
    let differential_station = station_id(at(f, 11))?;
    let navigation_status = navigation_status(at(f, 12))?;
    Ok(Sentence::Gns(Gns {
        talker,
        time,
        status: Validity::Valid(GnsData {
            modes,
            position,
            satellites,
            hdop,
            altitude,
            geoid_separation,
            differential_age,
            differential_station,
            navigation_status,
        }),
    }))
}

/// The highest differential reference station ID (SPEC-0007 criterion 20).
const MAX_STATION_ID: u16 = 4095;

/// A differential reference station ID: up to four digits, 0 to 4095, empty is absent.
fn station_id(text: &str) -> Result<Option<u16>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if text.len() > 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::InvalidNumber(Field::DifferentialStation));
    }
    match text.parse::<u16>() {
        Ok(id) if id <= MAX_STATION_ID => Ok(Some(id)),
        _ => Err(ParseError::OutOfRange(Field::DifferentialStation)),
    }
}

/// The first year of the GPS epoch: no GNSS time is older, so an earlier ZDA year is a clock that
/// has not been set (SPEC-0007 decision 4).
const FIRST_YEAR: u16 = 1980;

/// Day, month and year as `dd`, `mm` and `yyyy`. All three empty is absent; some empty is invalid.
fn day_month_year(day: &str, month: &str, year: &str) -> Result<Option<Date>, ParseError> {
    if day.is_empty() && month.is_empty() && year.is_empty() {
        return Ok(None);
    }
    let digits = |text: &str, length: usize| {
        if text.len() == length && text.bytes().all(|b| b.is_ascii_digit()) {
            text.parse::<u16>().ok()
        } else {
            None
        }
    };
    let (Some(day), Some(month), Some(year)) = (digits(day, 2), digits(month, 2), digits(year, 4))
    else {
        return Err(ParseError::InvalidDate);
    };
    if year < FIRST_YEAR {
        return Err(ParseError::InvalidDate);
    }
    calendar_date(day, month, year).map(Some)
}

/// The local zone: hours `hh` or `-hh` up to 13 and minutes `mm` up to 59, as signed minutes with
/// the sign of the hours (time added to local time to obtain UTC, criterion 21). Both empty is
/// absent; only one is invalid.
fn local_zone(hours: &str, minutes: &str) -> Result<Option<i16>, ParseError> {
    if hours.is_empty() && minutes.is_empty() {
        return Ok(None);
    }
    let (negative, hour_digits) = match hours.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, hours.strip_prefix('+').unwrap_or(hours)),
    };
    let two_digits = |text: &str| {
        if text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit()) {
            text.parse::<i16>().ok()
        } else {
            None
        }
    };
    let (Some(hours), Some(minutes)) = (two_digits(hour_digits), two_digits(minutes)) else {
        return Err(ParseError::InvalidLocalZone);
    };
    if hours > 13 || minutes > 59 {
        return Err(ParseError::InvalidLocalZone);
    }
    let total = hours * 60 + minutes;
    Ok(Some(if negative { -total } else { total }))
}

/// ZDA: time, day, month, year, local zone hours, local zone minutes.
fn decode_zda(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Zda(Zda {
        talker,
        time: time(at(f, 0))?,
        date: day_month_year(at(f, 1), at(f, 2), at(f, 3))?,
        local_zone_minutes: local_zone(at(f, 4), at(f, 5))?,
    }))
}

/// HDG: magnetic heading, deviation, E/W, variation, E/W.
fn decode_hdg(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Hdg(Hdg {
        talker,
        heading: angle(at(f, 0), Field::Heading)?,
        deviation: east_west_angle(at(f, 1), at(f, 2), Field::MagneticDeviation)?,
        variation: east_west_angle(at(f, 3), at(f, 4), Field::MagneticVariation)?,
    }))
}

/// HDM: magnetic heading, M.
fn decode_hdm(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 0), at(f, 1), "M", Field::Heading)?;
    Ok(Sentence::Hdm(Hdm {
        talker,
        heading: angle(at(f, 0), Field::Heading)?,
    }))
}

/// THS: true heading, mode. Valid only with mode `A`, `E`, `M` or `S`; anything else, including an
/// empty or unknown mode, is void and the heading is not read.
fn decode_ths(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let mode = match at(f, 1) {
        "A" => Some(HeadingMode::Autonomous),
        "E" => Some(HeadingMode::Estimated),
        "M" => Some(HeadingMode::Manual),
        "S" => Some(HeadingMode::Simulator),
        _ => None,
    };
    let status = match mode {
        Some(mode) => Validity::Valid(ThsData {
            heading: angle(at(f, 0), Field::Heading)?,
            mode,
        }),
        None => Validity::Void,
    };
    Ok(Sentence::Ths(Ths { talker, status }))
}

// --- SPEC-0009: MWV, MWD, VWR, MTW, VHW -------------------------------------------------------

/// Metres in one statute mile, exactly.
const STATUTE_MILE: f64 = 1609.344;
/// Kelvin at 0 °C.
const ZERO_CELSIUS: f64 = 273.15;

/// A speed or a pressure with the rounding its printed precision implies: a field with `d` digits
/// after the point stands for its value plus or minus half of 10^-`d`, in the field's own unit.
struct Reading {
    /// The value in the SI unit of its quantity (metres per second, pascal).
    value: f64,
    /// Half the rounding step in that unit.
    half_step: f64,
}

impl Reading {
    /// The same reading from a sender that may have cut the last digit off instead of rounding.
    fn cut_off(self) -> Self {
        Self {
            half_step: self.half_step * 2.0,
            ..self
        }
    }
}

/// Reads a non-negative field whose unit has already been checked. `unit_size` is the size of one
/// unit of the field in the SI unit of the quantity (metres per second for a speed, pascal for a
/// pressure). Empty is absent; a negative number is out of range.
fn reading(text: &str, unit_size: f64, field: Field) -> Result<Option<Reading>, ParseError> {
    let Some(value) = non_negative(text, field)? else {
        return Ok(None);
    };
    let decimals = text.find('.').map_or(0, |point| text.len() - point - 1);
    // At most a few digits: the field is a number that parsed, and sentences are short.
    let step = 10f64.powi(i32::try_from(decimals).unwrap_or(i32::MAX));
    Ok(Some(Reading {
        value: value * unit_size,
        half_step: 0.5 / step * unit_size,
    }))
}

/// The speed of a sentence that gives it in several units, in the order they are listed: the first
/// one present. Two that disagree by more than their printed precision allows are rejected
/// (SPEC-0009 criterion 12).
fn agreed_speed(readings: &[Option<Reading>]) -> Result<Option<f64>, ParseError> {
    agreed(readings, ParseError::InconsistentSpeed)
}

/// The value of a quantity that a sentence gives in several units: the first one present, or
/// `error` when two disagree by more than their printed precision allows. Speeds and the pressure
/// of MDA use the same rule (SPEC-0012 Design).
fn agreed(readings: &[Option<Reading>], error: ParseError) -> Result<Option<f64>, ParseError> {
    let present: Vec<&Reading> = readings.iter().flatten().collect();
    // Every pair, each with itself too (which always agrees): no index arithmetic to get wrong.
    let disagree = present.iter().any(|a| {
        present
            .iter()
            .any(|b| (a.value - b.value).abs() > a.half_step + b.half_step)
    });
    if disagree {
        return Err(error);
    }
    Ok(present.first().map(|reading| reading.value))
}

/// MWV: wind angle, reference, speed, unit, status.
///
/// Valid only with status `A`; otherwise void and nothing else is read.
fn decode_mwv(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if at(f, 4) != "A" {
        return Ok(Sentence::Mwv(Mwv {
            talker,
            status: Validity::Void,
            // Nothing else of a void sentence is read, and a garbage reference is not an error.
            void_reference: wind_reference(at(f, 1)),
        }));
    }
    let angle = angle(at(f, 0), Field::WindAngle)?;
    let reference = match at(f, 1) {
        "" => None,
        text => Some(wind_reference(text).ok_or(ParseError::InvalidIndicator(Field::Reference))?),
    };
    let speed = wind_speed(at(f, 2), at(f, 3))?;
    Ok(Sentence::Mwv(Mwv {
        talker,
        status: Validity::Valid(MwvData {
            angle,
            reference,
            speed,
        }),
        void_reference: None,
    }))
}

/// The MWV reference letter, `None` for an empty or unknown one.
fn wind_reference(text: &str) -> Option<WindReference> {
    match text {
        "R" => Some(WindReference::Relative),
        "T" => Some(WindReference::Theoretical),
        _ => None,
    }
}

/// A wind speed with its unit letter `K`, `M`, `N` or `S`, in metres per second. A speed needs its
/// letter, and a letter must be one of the four.
fn wind_speed(value: &str, letter: &str) -> Result<Option<f64>, ParseError> {
    let metres_per_second = match letter {
        "K" => 1.0 / 3.6,
        "M" => 1.0,
        "N" => KNOT,
        "S" => STATUTE_MILE / 3600.0,
        "" if value.is_empty() => return Ok(None),
        _ => return Err(ParseError::InvalidUnit(Field::WindSpeed)),
    };
    Ok(non_negative(value, Field::WindSpeed)?.map(|speed| speed * metres_per_second))
}

/// MWD: true direction, T, magnetic direction, M, speed (kn), N, speed (m/s), M.
fn decode_mwd(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 0), at(f, 1), "T", Field::WindDirection)?;
    unit(at(f, 2), at(f, 3), "M", Field::MagneticWindDirection)?;
    unit(at(f, 4), at(f, 5), "N", Field::WindSpeed)?;
    unit(at(f, 6), at(f, 7), "M", Field::WindSpeed)?;
    let speed = agreed_speed(&[
        reading(at(f, 4), KNOT, Field::WindSpeed)?,
        reading(at(f, 6), 1.0, Field::WindSpeed)?,
    ])?;
    Ok(Sentence::Mwd(Mwd {
        talker,
        direction_true: angle(at(f, 0), Field::WindDirection)?,
        direction_magnetic: angle(at(f, 2), Field::MagneticWindDirection)?,
        speed,
    }))
}

/// VWR: angle 0 to 180, `L` or `R`, speed in knots, m/s and km/h with their letters.
fn decode_vwr(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let (angle, speed) = relative_wind(f)?;
    Ok(Sentence::Vwr(Vwr {
        talker,
        angle,
        speed,
    }))
}

/// The fields VWR and VWT share (SPEC-0009 criteria 8 and 9, SPEC-0012 criteria 8 and 9): an
/// angle from 0 to 180 with `L` or `R`, and a speed in knots, m/s and km/h with their letters.
fn relative_wind(f: &[&str]) -> Result<(Option<Angle>, Option<f64>), ParseError> {
    unit(at(f, 2), at(f, 3), "N", Field::WindSpeed)?;
    unit(at(f, 4), at(f, 5), "M", Field::WindSpeed)?;
    unit(at(f, 6), at(f, 7), "K", Field::WindSpeed)?;
    let angle = match up_to(at(f, 0), Field::WindAngle, 180.0)? {
        None => None,
        Some(degrees) => Some(match at(f, 1) {
            "R" => Angle::from_degrees(degrees),
            // 180 is the same on both sides: +180. `+ 0.0` turns a negative zero into zero.
            "L" if degrees >= 180.0 => Angle::from_degrees(degrees),
            "L" => Angle::from_degrees(-degrees + 0.0),
            _ => return Err(ParseError::InvalidHemisphere(Field::WindAngle)),
        }),
    };
    let speed = agreed_speed(&[
        reading(at(f, 2), KNOT, Field::WindSpeed)?,
        reading(at(f, 4), 1.0, Field::WindSpeed)?,
        reading(at(f, 6), 1.0 / 3.6, Field::WindSpeed)?,
    ])?;
    Ok((angle, speed))
}

/// MTW: temperature in degrees Celsius, C.
fn decode_mtw(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Mtw(Mtw {
        talker,
        temperature: temperature(at(f, 0), at(f, 1))?,
    }))
}

/// A temperature in degrees Celsius with its unit letter, in kelvin. Empty is absent; below
/// absolute zero is out of range (SPEC-0009 criterion 10, SPEC-0012 criteria 4 and 7).
fn temperature(value: &str, letter: &str) -> Result<Option<f64>, ParseError> {
    unit(value, letter, "C", Field::Temperature)?;
    match number(value, Field::Temperature)? {
        Some(celsius) if celsius < -ZERO_CELSIUS => Err(ParseError::OutOfRange(Field::Temperature)),
        other => Ok(other.map(|celsius| celsius + ZERO_CELSIUS)),
    }
}

/// VHW: true heading, T, magnetic heading, M, speed (kn), N, speed (km/h), K.
fn decode_vhw(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 0), at(f, 1), "T", Field::Heading)?;
    unit(at(f, 2), at(f, 3), "M", Field::MagneticHeading)?;
    unit(at(f, 4), at(f, 5), "N", Field::Speed)?;
    unit(at(f, 6), at(f, 7), "K", Field::Speed)?;
    // Instruments cut a speed off as often as they round it, so each may be a whole step out.
    let speed_through_water = agreed_speed(&[
        reading(at(f, 4), KNOT, Field::Speed)?.map(Reading::cut_off),
        reading(at(f, 6), 1.0 / 3.6, Field::Speed)?.map(Reading::cut_off),
    ])?;
    Ok(Sentence::Vhw(Vhw {
        talker,
        heading_true: angle(at(f, 0), Field::Heading)?,
        heading_magnetic: angle(at(f, 2), Field::MagneticHeading)?,
        speed_through_water,
    }))
}

// --- SPEC-0010 decoders -----------------------------------------------------------------------

/// Metres in one nautical mile.
const NAUTICAL_MILE: f64 = 1852.0;
/// Radians per second in one degree per minute.
const DEGREE_PER_MINUTE: f64 = std::f64::consts::PI / 10_800.0;
/// The largest rate of turn a ROT may carry, in degrees per minute either way (SPEC-0010,
/// Decision 1).
const MAX_RATE_OF_TURN: f64 = 9999.9;
/// The largest rudder angle, in degrees either way (SPEC-0010, Decision 1).
const MAX_RUDDER_ANGLE: f64 = 180.0;
/// The largest propeller pitch, in percent of the maximum either way (SPEC-0010, Decision 1).
const MAX_PITCH: f64 = 100.0;

/// ROT: rate of turn in degrees per minute (negative: the bow turns to port), status.
///
/// Valid only with status `A`; otherwise void and the rate is not read.
fn decode_rot(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if at(f, 1) != "A" {
        return Ok(Sentence::Rot(Rot {
            talker,
            status: Validity::Void,
        }));
    }
    let rate_of_turn = match number(at(f, 0), Field::RateOfTurn)? {
        Some(rate) if rate.abs() > MAX_RATE_OF_TURN => {
            return Err(ParseError::OutOfRange(Field::RateOfTurn));
        }
        other => other.map(|rate| rate * DEGREE_PER_MINUTE),
    };
    Ok(Sentence::Rot(Rot {
        talker,
        status: Validity::Valid(RotData { rate_of_turn }),
    }))
}

/// One rudder of an RSA: an angle in degrees (negative to port) and its status. A status that is
/// not `A` gives no angle and the angle is not read.
fn rudder(angle: &str, status: &str) -> Result<Option<Angle>, ParseError> {
    if status != "A" {
        return Ok(None);
    }
    match number(angle, Field::RudderAngle)? {
        Some(degrees) if degrees.abs() > MAX_RUDDER_ANGLE => {
            Err(ParseError::OutOfRange(Field::RudderAngle))
        }
        other => Ok(other.map(Angle::from_degrees)),
    }
}

/// A rudder that has a sensor (a status or an angle) and does not say its angle is valid.
fn invalid_rudder(angle: &str, status: &str) -> bool {
    status != "A" && !(status.is_empty() && angle.is_empty())
}

/// RSA: starboard (or only) rudder angle, status, port rudder angle, status.
fn decode_rsa(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Rsa(Rsa {
        talker,
        starboard: rudder(at(f, 0), at(f, 1))?,
        port: rudder(at(f, 2), at(f, 3))?,
        starboard_void: invalid_rudder(at(f, 0), at(f, 1)),
        port_void: invalid_rudder(at(f, 2), at(f, 3)),
    }))
}

/// RPM: source `S` or `E`, number, revolutions per minute, pitch in percent, status.
///
/// Valid only with status `A`; otherwise void, and only what it is about is kept, if it can be read.
fn decode_rpm(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let source = match at(f, 0) {
        "" => Ok(None),
        "S" => Ok(Some(RpmSource::Shaft)),
        "E" => Ok(Some(RpmSource::Engine)),
        _ => Err(ParseError::InvalidIndicator(Field::Source)),
    };
    let number_of_source = small_integer(at(f, 1), Field::Number);
    if at(f, 4) != "A" {
        let source = source.ok().flatten();
        return Ok(Sentence::Rpm(Rpm {
            talker,
            status: Validity::Void,
            void_source: source.zip(number_of_source.ok().flatten()),
        }));
    }
    let (source, number_of_source) = (source?, number_of_source?);
    let speed = non_negative(at(f, 2), Field::Revolutions)?.map(|rpm| rpm / 60.0);
    let pitch = match number(at(f, 3), Field::Pitch)? {
        Some(percent) if percent.abs() > MAX_PITCH => {
            return Err(ParseError::OutOfRange(Field::Pitch));
        }
        other => other.map(|percent| percent / 100.0),
    };
    Ok(Sentence::Rpm(Rpm {
        talker,
        status: Validity::Valid(RpmData {
            source,
            number: number_of_source,
            speed,
            pitch,
        }),
        void_source: None,
    }))
}

/// A VLW distance in nautical miles, `N`, as metres. The letter is checked even next to an empty
/// value.
fn distance(f: &[&str], index: usize) -> Result<Option<f64>, ParseError> {
    unit(at(f, index), at(f, index + 1), "N", Field::Distance)?;
    Ok(non_negative(at(f, index), Field::Distance)?.map(|miles| miles * NAUTICAL_MILE))
}

/// VLW: total and since-reset distance through the water, then (NMEA 3) over the ground.
///
/// Four fields or eight; the table accepts 4 to 8, and this rejects the three in between.
fn decode_vlw(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if !matches!(f.len(), 4 | 8) {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    Ok(Sentence::Vlw(Vlw {
        talker,
        water_total: distance(f, 0)?,
        water_since_reset: distance(f, 2)?,
        ground_total: distance(f, 4)?,
        ground_since_reset: distance(f, 6)?,
    }))
}

/// DBK: depth below the keel, laid out and decoded like a DBT.
fn decode_dbk(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let depth = depth_in_three_units(f)?;
    Ok(Sentence::Dbk(Dbk { talker, depth }))
}

/// DBS: depth below the surface, laid out and decoded like a DBT.
fn decode_dbs(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let depth = depth_in_three_units(f)?;
    Ok(Sentence::Dbs(Dbs { talker, depth }))
}

// --- SPEC-0011 decoders -----------------------------------------------------------------------

/// The largest satellite ID a GSA may carry (SPEC-0011, Decision 5).
const MAX_SATELLITE_ID: u16 = 999;

/// One satellite slot of a GSA: empty, or a whole number from 0 to [`MAX_SATELLITE_ID`].
fn satellite_id(text: &str) -> Result<Option<u16>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::InvalidNumber(Field::Satellite));
    }
    match text.parse::<u16>() {
        Ok(id) if id <= MAX_SATELLITE_ID => Ok(Some(id)),
        _ => Err(ParseError::OutOfRange(Field::Satellite)),
    }
}

/// The field after the dilutions of a GSA: the GNSS system ID. Some receivers put a fourth
/// dilution there, which has a decimal point and is not read (SPEC-0011).
fn system_id(text: &str) -> Result<Option<u8>, ParseError> {
    if text.contains('.') {
        non_negative(text, Field::System)?;
        return Ok(None);
    }
    small_integer(text, Field::System)
}

/// GSA: selection mode, fix mode, twelve satellite slots, PDOP, HDOP, VDOP and, from NMEA 4.11, the
/// GNSS system ID.
///
/// There is no validity flag: a fix mode of 1 is kept, not voided (SPEC-0011, Decision 3).
fn decode_gsa(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let selection = match at(f, 0) {
        "" => None,
        "M" => Some(GsaSelection::Manual),
        "A" => Some(GsaSelection::Automatic),
        _ => return Err(ParseError::InvalidIndicator(Field::Mode)),
    };
    let fix = match small_integer(at(f, 1), Field::FixMode)? {
        None => None,
        Some(1) => Some(GsaFix::NoFix),
        Some(2) => Some(GsaFix::Fix2d),
        Some(3) => Some(GsaFix::Fix3d),
        Some(_) => return Err(ParseError::OutOfRange(Field::FixMode)),
    };
    let slots = match f.len() {
        17 | 18 => 12,
        29 => 24,
        found => return Err(ParseError::FieldCount { found }),
    };
    let dops = 2 + slots;
    let mut satellites = Vec::new();
    for slot in 2..dops {
        if let Some(id) = satellite_id(at(f, slot))? {
            satellites.push(id);
        }
    }
    Ok(Sentence::Gsa(Gsa {
        talker,
        selection,
        fix,
        satellites,
        pdop: non_negative(at(f, dops), Field::Dilution)?,
        hdop: non_negative(at(f, dops + 1), Field::Dilution)?,
        vdop: non_negative(at(f, dops + 2), Field::Dilution)?,
        system_id: system_id(at(f, dops + 3))?,
    }))
}

/// GST: time, RMS residual, error ellipse (two axes, orientation) and the three deviations.
///
/// There is no validity flag and no upper bound (SPEC-0011, Decision 5).
fn decode_gst(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Gst(Gst {
        talker,
        time: time(at(f, 0))?,
        rms: non_negative(at(f, 1), Field::Deviation)?,
        semi_major: non_negative(at(f, 2), Field::Deviation)?,
        semi_minor: non_negative(at(f, 3), Field::Deviation)?,
        orientation: orientation(at(f, 4))?,
        latitude_deviation: non_negative(at(f, 5), Field::Deviation)?,
        longitude_deviation: non_negative(at(f, 6), Field::Deviation)?,
        altitude_deviation: non_negative(at(f, 7), Field::Deviation)?,
    }))
}

/// GBS: time, the three expected errors, the suspected satellite, its probability of missed detection,
/// bias and deviation, then (NMEA 4.10) the system and signal IDs, both or neither.
fn decode_gbs(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if !matches!(f.len(), 8 | 10) {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    Ok(Sentence::Gbs(Gbs {
        talker,
        time: time(at(f, 0))?,
        latitude_error: number(at(f, 1), Field::Error)?,
        longitude_error: number(at(f, 2), Field::Error)?,
        altitude_error: number(at(f, 3), Field::Error)?,
        satellite: satellite_id(at(f, 4))?,
        missed_detection: non_negative(at(f, 5), Field::Probability)?,
        bias: number(at(f, 6), Field::Bias)?,
        bias_deviation: non_negative(at(f, 7), Field::Deviation)?,
        system_id: small_integer(at(f, 8), Field::System)?,
        signal_id: signal_id(at(f, 9))?,
    }))
}

/// GRS: time, mode, twelve residuals, then (NMEA 4.10) the system and signal IDs, both or neither.
fn decode_grs(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if !matches!(f.len(), 14 | 16) {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    let mode = match at(f, 1) {
        "" => None,
        "0" => Some(GrsMode::UsedInFix),
        "1" => Some(GrsMode::Recomputed),
        _ => return Err(ParseError::InvalidIndicator(Field::Mode)),
    };
    let mut residuals = [None; 12];
    for (slot, residual) in residuals.iter_mut().enumerate() {
        *residual = number(at(f, 2 + slot), Field::Residual)?;
    }
    Ok(Sentence::Grs(Grs {
        talker,
        time: time(at(f, 0))?,
        mode,
        residuals,
        system_id: small_integer(at(f, 14), Field::System)?,
        signal_id: signal_id(at(f, 15))?,
    }))
}

/// The most a radar target number can be (SPEC-0118, Decision 5).
const MAX_TARGET_NUMBER: u16 = 1023;

/// DTM: local datum, subdivision, then the latitude and longitude offsets in minutes with their
/// letters, the altitude offset and the reference datum. A Saab R4 sends the first two only.
fn decode_dtm(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if !matches!(f.len(), 2 | 8) {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    Ok(Sentence::Dtm(Dtm {
        talker,
        local_datum: plain_text(at(f, 0), Field::Datum)?,
        subdivision: plain_text(at(f, 1), Field::Datum)?,
        latitude_offset: datum_offset(at(f, 2), at(f, 3), &LATITUDE)?,
        longitude_offset: datum_offset(at(f, 4), at(f, 5), &LONGITUDE)?,
        altitude_offset: number(at(f, 6), Field::Altitude)?,
        reference_datum: plain_text(at(f, 7), Field::Datum)?,
    }))
}

/// An offset in minutes of arc and its hemisphere letter, as a signed angle.
fn datum_offset(value: &str, letter: &str, axis: &Axis) -> Result<Option<Angle>, ParseError> {
    let Some(minutes) = up_to(value, axis.field, axis.max_degrees * 60.0)? else {
        return Ok(None);
    };
    let degrees = minutes / 60.0;
    if letter == axis.positive {
        Ok(Some(Angle::from_degrees(degrees)))
    } else if letter == axis.negative {
        // `+ 0.0` turns a negative zero into zero.
        Ok(Some(Angle::from_degrees(-degrees + 0.0)))
    } else {
        Err(ParseError::InvalidHemisphere(axis.field))
    }
}

/// A VBW speed in knots, present only when its status is `A`.
fn vbw_speed(value: &str, status: &str) -> Result<Option<f64>, ParseError> {
    match status {
        "A" => Ok(number(value, Field::Speed)?.map(|knots| knots * KNOT)),
        "V" | "" => Ok(None),
        _ => Err(ParseError::InvalidIndicator(Field::Status)),
    }
}

/// VBW: water speeds and status, ground speeds and status, then (NMEA 3) the stern transverse
/// water and ground speeds, each with its status.
fn decode_vbw(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if !matches!(f.len(), 6 | 10) {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    Ok(Sentence::Vbw(Vbw {
        talker,
        water_longitudinal: vbw_speed(at(f, 0), at(f, 2))?,
        water_transverse: vbw_speed(at(f, 1), at(f, 2))?,
        ground_longitudinal: vbw_speed(at(f, 3), at(f, 5))?,
        ground_transverse: vbw_speed(at(f, 4), at(f, 5))?,
        stern_water_transverse: vbw_speed(at(f, 6), at(f, 7))?,
        stern_ground_transverse: vbw_speed(at(f, 8), at(f, 9))?,
    }))
}

fn target_number(text: &str) -> Result<Option<u16>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    // go-nmea's TLB examples write it as `2.0`.
    let text = text.strip_suffix(".0").unwrap_or(text);
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::InvalidNumber(Field::TargetNumber));
    }
    match text.parse::<u16>() {
        Ok(number) if number <= MAX_TARGET_NUMBER => Ok(Some(number)),
        _ => Err(ParseError::OutOfRange(Field::TargetNumber)),
    }
}

/// A bearing or course with its `T` or `R`; without the letter it is absent.
fn target_angle(
    value: &str,
    letter: &str,
    field: Field,
) -> Result<Option<TargetAngle>, ParseError> {
    let angle = angle(value, field)?;
    let reference = match letter {
        "T" => TargetReference::True,
        "R" => TargetReference::Relative,
        "" => return Ok(None),
        _ => return Err(ParseError::InvalidIndicator(Field::BearingReference)),
    };
    Ok(angle.map(|angle| TargetAngle { angle, reference }))
}

fn target_status(text: &str) -> Result<Option<TargetStatus>, ParseError> {
    match text {
        "" => Ok(None),
        "L" => Ok(Some(TargetStatus::Lost)),
        "Q" => Ok(Some(TargetStatus::Acquiring)),
        "T" => Ok(Some(TargetStatus::Tracking)),
        _ => Err(ParseError::InvalidIndicator(Field::Status)),
    }
}

fn reference_target(text: &str) -> Result<bool, ParseError> {
    match text {
        "" => Ok(false),
        "R" => Ok(true),
        _ => Err(ParseError::InvalidIndicator(Field::Reference)),
    }
}

/// TTM: number, distance, bearing and reference, speed, course and reference, CPA distance and
/// time, unit, name, status, reference target, then (NMEA 3) time and acquisition.
fn decode_ttm(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if !(13..=15).contains(&f.len()) {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    // Metres in one unit of distance, and metres per second in one unit of speed.
    let units = match at(f, 9) {
        "" => None,
        "K" => Some((1000.0, 1.0 / 3.6)),
        "N" => Some((NAUTICAL_MILE, KNOT)),
        "S" => Some((STATUTE_MILE, STATUTE_MILE / 3600.0)),
        _ => return Err(ParseError::InvalidUnit(Field::Distance)),
    };
    let distance = non_negative(at(f, 1), Field::Distance)?;
    let speed = non_negative(at(f, 4), Field::Speed)?;
    let cpa = non_negative(at(f, 7), Field::Range)?;
    let acquisition = match at(f, 14) {
        "" => None,
        "A" => Some(Acquisition::Automatic),
        "M" => Some(Acquisition::Manual),
        "R" => Some(Acquisition::Reported),
        _ => return Err(ParseError::InvalidIndicator(Field::Mode)),
    };
    Ok(Sentence::Ttm(Ttm {
        talker,
        number: target_number(at(f, 0))?,
        distance: units.and_then(|(metres, _)| distance.map(|d| d * metres)),
        bearing: target_angle(at(f, 2), at(f, 3), Field::Bearing)?,
        speed: units.and_then(|(_, per_second)| speed.map(|s| s * per_second)),
        course: target_angle(at(f, 5), at(f, 6), Field::Course)?,
        cpa: units.and_then(|(metres, _)| cpa.map(|d| d * metres)),
        time_to_cpa: number(at(f, 8), Field::TimeToCpa)?.map(|minutes| minutes * 60.0),
        name: plain_text(at(f, 10), Field::Name)?,
        status: target_status(at(f, 11))?,
        reference_target: reference_target(at(f, 12))?,
        time: time(at(f, 13))?,
        acquisition,
    }))
}

/// TLL: number, position, name, time, status and reference target.
fn decode_tll(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if f.len() != 9 {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    Ok(Sentence::Tll(Tll {
        talker,
        number: target_number(at(f, 0))?,
        position: position(at(f, 1), at(f, 2), at(f, 3), at(f, 4))?,
        name: plain_text(at(f, 5), Field::Name)?,
        time: time(at(f, 6))?,
        status: target_status(at(f, 7))?,
        reference_target: reference_target(at(f, 8))?,
    }))
}

/// TLB: pairs of target number and label.
fn decode_tlb(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if f.len() < 2 || !f.len().is_multiple_of(2) {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    let mut targets = Vec::with_capacity(f.len() / 2);
    for pair in f.as_chunks::<2>().0 {
        let target = TargetLabel {
            number: target_number(at(pair, 0))?,
            label: plain_text(at(pair, 1), Field::Name)?,
        };
        if target.number.is_some() || target.label.is_some() {
            targets.push(target);
        }
    }
    Ok(Sentence::Tlb(Tlb { talker, targets }))
}

/// An OSD reference letter: `B`, `M`, `W`, `R` or `P`; empty is absent.
fn osd_reference(text: &str) -> Result<Option<OsdReference>, ParseError> {
    match text {
        "" => Ok(None),
        "B" => Ok(Some(OsdReference::BottomTrack)),
        "M" => Ok(Some(OsdReference::Manual)),
        "W" => Ok(Some(OsdReference::Water)),
        "R" => Ok(Some(OsdReference::Radar)),
        "P" => Ok(Some(OsdReference::PositioningSystem)),
        _ => Err(ParseError::InvalidIndicator(Field::Reference)),
    }
}

/// OSD: heading, heading status, course, course reference, speed, speed reference, set, drift and
/// the speed unit.
///
/// The status applies to the heading only (SPEC-0011, Decision 4). The unit applies to the speed and
/// the drift.
fn decode_osd(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let heading = if at(f, 1) == "A" {
        angle(at(f, 0), Field::Heading)?
    } else {
        None
    };
    let course = angle(at(f, 2), Field::Course)?;
    let course_reference = osd_reference(at(f, 3))?;
    let speed = non_negative(at(f, 4), Field::Speed)?;
    let speed_reference = osd_reference(at(f, 5))?;
    let set = angle(at(f, 6), Field::Set)?;
    let drift = non_negative(at(f, 7), Field::Drift)?;
    let metres_per_second = match at(f, 8) {
        "K" => 1.0 / 3.6,
        "N" => KNOT,
        "S" => STATUTE_MILE / 3600.0,
        "" if speed.is_none() && drift.is_none() => 1.0,
        _ => return Err(ParseError::InvalidUnit(Field::Speed)),
    };
    Ok(Sentence::Osd(Osd {
        talker,
        heading,
        course,
        course_reference,
        speed: speed.map(|value| value * metres_per_second),
        speed_reference,
        set,
        drift: drift.map(|value| value * metres_per_second),
    }))
}

// --- Navigation sentences (SPEC-0013) ---------------------------------------------------------

/// A waypoint identifier: empty is absent; anything else is kept as sent, unless it holds an ASCII
/// control character (it is shown and recorded). The framing already bounds its length.
fn waypoint_id(text: &str) -> Result<Option<WaypointId>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if text.bytes().any(|b| b.is_ascii_control()) {
        return Err(ParseError::InvalidWaypointId(Field::WaypointId));
    }
    Ok(Some(WaypointId(text.to_string())))
}

/// An arrival flag: `A` is `true`, `V` is `false`, empty is absent.
fn arrival_flag(text: &str) -> Result<Option<bool>, ParseError> {
    match text {
        "" => Ok(None),
        "A" => Ok(Some(true)),
        "V" => Ok(Some(false)),
        _ => Err(ParseError::InvalidIndicator(Field::Arrival)),
    }
}

/// A bearing with the reference letter next to it (`T` or `M`). A letter that is not one of them is
/// an error; a missing letter is an error only when the bearing is there. Never converted.
fn bearing(value: &str, letter: &str) -> Result<Option<Bearing>, ParseError> {
    let reference = match letter {
        "T" => Some(BearingReference::True),
        "M" => Some(BearingReference::Magnetic),
        "" if value.is_empty() => None,
        _ => return Err(ParseError::InvalidIndicator(Field::BearingReference)),
    };
    let angle = angle(value, Field::Bearing)?;
    Ok(angle
        .zip(reference)
        .map(|(angle, reference)| Bearing { angle, reference }))
}

/// A bearing whose letter the sentence fixes (`T` or `M`).
fn fixed_bearing(value: &str, letter: &str, expected: &str) -> Result<Option<Angle>, ParseError> {
    unit(value, letter, expected, Field::Bearing)?;
    angle(value, Field::Bearing)
}

/// A distance in nautical miles with its unit letter, returned in metres.
fn nautical_miles(value: &str, letter: &str, field: Field) -> Result<Option<f64>, ParseError> {
    unit(value, letter, "N", field)?;
    Ok(non_negative(value, field)?.map(|miles| miles * NAUTICAL_MILE))
}

/// A cross-track error: the magnitude in nautical miles, with its unit letter unless the sentence
/// has none (RMB), and the sender's `L` or `R`. An invalid letter is an error even without a
/// magnitude; with no magnitude there is no cross-track error.
fn cross_track(
    magnitude: &str,
    direction: &str,
    unit_letter: Option<&str>,
) -> Result<Option<CrossTrack>, ParseError> {
    let steer = match direction {
        "" => None,
        "L" => Some(Steer::Left),
        "R" => Some(Steer::Right),
        _ => return Err(ParseError::InvalidIndicator(Field::Steer)),
    };
    let distance = match unit_letter {
        Some(letter) => nautical_miles(magnitude, letter, Field::CrossTrack)?,
        None => non_negative(magnitude, Field::CrossTrack)?.map(|miles| miles * NAUTICAL_MILE),
    };
    Ok(distance.map(|distance| CrossTrack { distance, steer }))
}

/// Whether the two status fields of an APB or XTE let the data through: the first must be `A`
/// and the second (the Loran-C cycle lock) must be `A` or empty. `V`, and any letter the standard
/// does not define there, voids, as for the first field (SPEC-0013, Decision 3).
fn statuses_allow(first: &str, second: &str) -> bool {
    first == "A" && (second.is_empty() || second == "A")
}

/// APB: status, cycle-lock status, cross-track error, direction to steer, unit, arrival circle,
/// perpendicular, bearing origin to destination and its reference, destination, bearing to the
/// destination and its reference, heading to steer and its reference, and (NMEA 2.3) mode.
fn decode_apb(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let mode = optional_mode(at(f, 14)).filter(|_| statuses_allow(at(f, 0), at(f, 1)));
    let Some(mode) = mode else {
        return Ok(Sentence::Apb(Apb {
            talker,
            status: Validity::Void,
        }));
    };
    Ok(Sentence::Apb(Apb {
        talker,
        status: Validity::Valid(ApbData {
            cross_track: cross_track(at(f, 2), at(f, 3), Some(at(f, 4)))?,
            arrival_circle_entered: arrival_flag(at(f, 5))?,
            perpendicular_passed: arrival_flag(at(f, 6))?,
            bearing_origin_to_destination: bearing(at(f, 7), at(f, 8))?,
            destination: waypoint_id(at(f, 9))?,
            bearing_to_destination: bearing(at(f, 10), at(f, 11))?,
            heading_to_steer: bearing(at(f, 12), at(f, 13))?,
            mode,
        }),
    }))
}

/// BOD: true bearing, `T`, magnetic bearing, `M`, destination and (when a route is active) origin.
fn decode_bod(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Bod(Bod {
        talker,
        bearing_true: fixed_bearing(at(f, 0), at(f, 1), "T")?,
        bearing_magnetic: fixed_bearing(at(f, 2), at(f, 3), "M")?,
        destination: waypoint_id(at(f, 4))?,
        origin: waypoint_id(at(f, 5))?,
    }))
}

/// BWW: true bearing, `T`, magnetic bearing, `M`, TO waypoint, FROM waypoint (SPEC-0015).
fn decode_bww(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Bww(Bww {
        talker,
        bearing_true: fixed_bearing(at(f, 0), at(f, 1), "T")?,
        bearing_magnetic: fixed_bearing(at(f, 2), at(f, 3), "M")?,
        destination: waypoint_id(at(f, 4))?,
        origin: waypoint_id(at(f, 5))?,
    }))
}

/// WNC: the distance in nautical miles and in kilometres, TO waypoint, FROM waypoint (SPEC-0015).
/// Two distances that differ by more than their printed precision allows are rejected.
fn decode_wnc(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 0), at(f, 1), "N", Field::Distance)?;
    unit(at(f, 2), at(f, 3), "K", Field::Distance)?;
    let distance = agreed(
        &[
            reading(at(f, 0), NAUTICAL_MILE, Field::Distance)?,
            reading(at(f, 2), 1000.0, Field::Distance)?,
        ],
        ParseError::InconsistentDistance,
    )?;
    Ok(Sentence::Wnc(Wnc {
        talker,
        distance,
        destination: waypoint_id(at(f, 4))?,
        origin: waypoint_id(at(f, 5))?,
    }))
}

/// WDC: distance in nautical miles, `N`, waypoint (SPEC-0015).
fn decode_wdc(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Wdc(Wdc {
        talker,
        distance: nautical_miles(at(f, 0), at(f, 1), Field::Distance)?,
        waypoint: waypoint_id(at(f, 2))?,
    }))
}

/// WDR: laid out like a WDC, along the rhumb line (SPEC-0015).
fn decode_wdr(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Wdr(Wdr {
        talker,
        distance: nautical_miles(at(f, 0), at(f, 1), Field::Distance)?,
        waypoint: waypoint_id(at(f, 2))?,
    }))
}

/// WFM: `A` when the sender follows its route by itself, `V` when it does not (SPEC-0015).
fn decode_wfm(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let following_route = match at(f, 0) {
        "" => None,
        "A" => Some(true),
        "V" => Some(false),
        _ => return Err(ParseError::InvalidIndicator(Field::RouteFollowing)),
    };
    Ok(Sentence::Wfm(Wfm {
        talker,
        following_route,
    }))
}

/// VDR: set true, `T`, set magnetic, `M`, drift in knots, `N` (SPEC-0015).
fn decode_vdr(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 0), at(f, 1), "T", Field::Set)?;
    unit(at(f, 2), at(f, 3), "M", Field::Set)?;
    unit(at(f, 4), at(f, 5), "N", Field::Drift)?;
    Ok(Sentence::Vdr(Vdr {
        talker,
        set_true: angle(at(f, 0), Field::Set)?,
        set_magnetic: angle(at(f, 2), Field::Set)?,
        drift: non_negative(at(f, 4), Field::Drift)?.map(|knots| knots * KNOT),
    }))
}

/// A sentence's place in a group: a whole number 1 to `max`. A sentence that cannot be placed in its
/// group is of no use, so an empty field is out of range, not absent (SPEC-0016, criterion 3).
fn group_position(text: &str, field: Field, max: u8) -> Result<u8, ParseError> {
    match small_integer(text, field)? {
        Some(value) if (1..=max).contains(&value) => Ok(value),
        _ => Err(ParseError::OutOfRange(field)),
    }
}

/// The total (1 to `max`) and the number of a multi-sentence message, the number no larger than the
/// total. The most is 9 for GSV and RTE, and 99 for TXT.
fn group_header(total: &str, number: &str, max: u8) -> Result<(u8, u8), ParseError> {
    let total = group_position(total, Field::Total, max)?;
    let number = group_position(number, Field::Number, max)?;
    if number > total {
        return Err(ParseError::OutOfRange(Field::Number));
    }
    Ok((total, number))
}

/// A signed angle in degrees, -`limit` to `limit` inclusive (an elevation, a roll, a pitch).
fn signed_angle(text: &str, field: Field, limit: f64) -> Result<Option<Angle>, ParseError> {
    match number(text, field)? {
        Some(degrees) if !(-limit..=limit).contains(&degrees) => Err(ParseError::OutOfRange(field)),
        other => Ok(other.map(Angle::from_degrees)),
    }
}

/// One block of a GSV: id, elevation, azimuth and SNR; the SNR may be missing from the sentence.
/// A block with nothing in it is padding and is not a satellite (SPEC-0016, Decision 2).
fn satellite_block(block: &[&str]) -> Result<Option<SatelliteInView>, ParseError> {
    if block.iter().all(|text| text.is_empty()) {
        return Ok(None);
    }
    Ok(Some(SatelliteInView {
        id: satellite_id(at(block, 0))?,
        elevation: signed_angle(at(block, 1), Field::Elevation, 90.0)?,
        azimuth: angle(at(block, 2), Field::Azimuth)?,
        snr_db: up_to(at(block, 3), Field::Snr, 99.0)?,
    }))
}

/// A GSV signal id: up to two letters or digits, kept as sent (SPEC-0016, Decision 4).
fn signal_id(text: &str) -> Result<Option<String>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if text.len() > 2 || !text.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(ParseError::InvalidIndicator(Field::SignalId));
    }
    Ok(Some(text.to_string()))
}

/// GSV: total, number, satellites in view, blocks of id, elevation, azimuth and SNR, and the signal
/// id of NMEA 4.10 (SPEC-0016). After the three header fields come whole blocks, then either
/// nothing, one signal id field, or the first three fields of a block (no SNR).
fn decode_gsv(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let rest = f.get(3..).unwrap_or(&[]);
    let extra = rest.len() % 4;
    if extra == 2 {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    let (total_sentences, number) = group_header(at(f, 0), at(f, 1), 9)?;
    let satellites_in_view = small_integer(at(f, 2), Field::Satellites)?;
    let (blocks, signal) = if extra == 1 {
        rest.split_at(rest.len() - 1)
    } else {
        (rest, &[][..])
    };
    let mut satellites = Vec::new();
    for block in blocks.chunks(4) {
        satellites.extend(satellite_block(block)?);
    }
    Ok(Sentence::Gsv(Gsv {
        talker,
        total_sentences,
        number,
        satellites_in_view,
        satellites,
        signal_id: signal_id(at(signal, 0))?,
    }))
}

/// A list of waypoints, each as sent. Empty entries at the end are dropped; an empty one before
/// another entry is an error, since dropping it would remove a leg without a trace (SPEC-0016,
/// Decision 6).
fn waypoint_list(entries: &[&str]) -> Result<Vec<WaypointId>, ParseError> {
    let used = entries
        .iter()
        .rposition(|text| !text.is_empty())
        .map_or(0, |last| last + 1);
    let mut waypoints = Vec::new();
    for text in &entries[..used] {
        match waypoint_id(text)? {
            Some(id) => waypoints.push(id),
            None => return Err(ParseError::EmptyRouteEntry),
        }
    }
    Ok(waypoints)
}

/// RTE: total, number, mode (`c` or `w`), route id, waypoints (SPEC-0016).
fn decode_rte(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let (total_sentences, number) = group_header(at(f, 0), at(f, 1), 9)?;
    let mode = match at(f, 2) {
        "" => None,
        "c" | "C" => Some(RouteMode::Complete),
        "w" | "W" => Some(RouteMode::Working),
        _ => return Err(ParseError::InvalidIndicator(Field::Mode)),
    };
    Ok(Sentence::Rte(Rte {
        talker,
        total_sentences,
        number,
        mode,
        route_id: waypoint_id(at(f, 3))?,
        waypoints: waypoint_list(f.get(4..).unwrap_or(&[]))?,
    }))
}

/// R00: the waypoints of the active route (SPEC-0016).
fn decode_r00(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::R00(R00 {
        talker,
        waypoints: waypoint_list(f)?,
    }))
}

/// A text field kept as sent (an XDR group, a TXT, an ALR); an ASCII control character is an error.
fn plain_text(text: &str, field: Field) -> Result<Option<String>, ParseError> {
    if text.bytes().any(|b| b.is_ascii_control()) {
        return Err(ParseError::InvalidIndicator(field));
    }
    Ok((!text.is_empty()).then(|| text.to_string()))
}

/// XDR: groups of type, value, unit and name, each kept as sent (SPEC-0017). The meaning of a group
/// is not decided here (Decision 1).
fn decode_xdr(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    if !f.len().is_multiple_of(4) {
        return Err(ParseError::FieldCount { found: f.len() });
    }
    let mut groups = Vec::with_capacity(f.len() / 4);
    for group in f.as_chunks::<4>().0 {
        groups.push(Transducer {
            kind: plain_text(at(group, 0), Field::TransducerType)?,
            value: number(at(group, 1), Field::Value)?,
            unit: plain_text(at(group, 2), Field::Unit)?,
            name: plain_text(at(group, 3), Field::Name)?,
        });
    }
    Ok(Sentence::Xdr(Xdr { talker, groups }))
}

/// An alarm number: a whole number 0 to 999 (SPEC-0018, Decision 4).
fn alarm_number(text: &str) -> Result<Option<u16>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ParseError::InvalidNumber(Field::Alarm));
    }
    match text.parse::<u16>() {
        Ok(value) if value <= 999 => Ok(Some(value)),
        _ => Err(ParseError::OutOfRange(Field::Alarm)),
    }
}

/// An `A` or `V` field: `A` is `true`, `V` is `false`, empty is absent.
fn a_or_v(text: &str, field: Field) -> Result<Option<bool>, ParseError> {
    match text {
        "" => Ok(None),
        "A" => Ok(Some(true)),
        "V" => Ok(Some(false)),
        _ => Err(ParseError::InvalidIndicator(field)),
    }
}

/// VDM: total, number, sequence id, channel, armored payload, fill bits (SPEC-0019).
fn decode_vdm(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    decode_ais_sentence(false, talker, f)
}

/// VDO: the same layout, from this ship's own transponder.
fn decode_vdo(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    decode_ais_sentence(true, talker, f)
}

fn decode_ais_sentence(own: bool, talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let (total_sentences, number) = group_header(at(f, 0), at(f, 1), 9)?;
    let sequence = match small_integer(at(f, 2), Field::Sequence)? {
        Some(digit) if digit > 9 => return Err(ParseError::OutOfRange(Field::Sequence)),
        other => other,
    };
    let channel = match at(f, 3) {
        "" => None,
        "A" => Some(AisChannel::A),
        "B" => Some(AisChannel::B),
        "1" => Some(AisChannel::One),
        "2" => Some(AisChannel::Two),
        _ => return Err(ParseError::InvalidIndicator(Field::Channel)),
    };
    let payload = at(f, 4);
    if payload.is_empty() {
        return Err(ParseError::OutOfRange(Field::Payload));
    }
    // The 6-bit alphabet: `0` to `W` and `` ` `` to `w`.
    if !payload
        .bytes()
        .all(|b| matches!(b, b'0'..=b'W' | b'`'..=b'w'))
    {
        return Err(ParseError::InvalidIndicator(Field::Payload));
    }
    let fill_bits = match small_integer(at(f, 5), Field::FillBits)? {
        Some(fill) if fill <= 5 => fill,
        _ => return Err(ParseError::OutOfRange(Field::FillBits)),
    };
    Ok(Sentence::Vdm(Vdm {
        talker,
        own,
        total_sentences,
        number,
        sequence,
        channel,
        payload: payload.to_string(),
        fill_bits,
    }))
}

/// TXT: total, number, text identifier, text (SPEC-0018). The text is as sent.
fn decode_txt(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let (total_sentences, number) = group_header(at(f, 0), at(f, 1), 99)?;
    let text_id = match small_integer(at(f, 2), Field::TextId)? {
        Some(value) if value > 99 => return Err(ParseError::OutOfRange(Field::TextId)),
        other => other,
    };
    Ok(Sentence::Txt(Txt {
        talker,
        total_sentences,
        number,
        text_id,
        // Receivers write commas in their texts, so everything after the identifier is the text.
        text: plain_text(&f.get(3..).unwrap_or_default().join(","), Field::Text)?,
    }))
}

/// ALR: time of the change, alarm number, condition, acknowledge state, text (SPEC-0018).
fn decode_alr(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Alr(Alr {
        talker,
        time: time(at(f, 0))?,
        alarm: alarm_number(at(f, 1))?,
        threshold_exceeded: a_or_v(at(f, 2), Field::Condition)?,
        acknowledged: a_or_v(at(f, 3), Field::Acknowledge)?,
        text: plain_text(at(f, 4), Field::Text)?,
    }))
}

/// A two-digit code of a DSC or DSE; any two digits are a code, named or not (SPEC-0034).
fn dsc_code(text: &str, field: Field) -> Result<Option<u8>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    match text.as_bytes() {
        [tens, units] if tens.is_ascii_digit() && units.is_ascii_digit() => {
            Ok(Some((tens - b'0') * 10 + (units - b'0')))
        }
        _ => Err(ParseError::InvalidNumber(field)),
    }
}

/// An address or MMSI of a DSC or DSE: 9 or 10 digits, kept as sent.
fn dsc_address(text: &str) -> Result<Option<String>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    if matches!(text.len(), 9 | 10) && text.bytes().all(|b| b.is_ascii_digit()) {
        Ok(Some(text.to_string()))
    } else {
        Err(ParseError::InvalidNumber(Field::DscAddress))
    }
}

/// DSC: a digital selective calling call as received (SPEC-0034). Fewer than eleven fields decode,
/// the rest absent (Decision 3).
fn decode_dsc(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let end_of_sequence = match at(f, 9) {
        "" => None,
        "R" => Some(EndOfSequence::AcknowledgementRequested),
        "B" => Some(EndOfSequence::Acknowledgement),
        "S" => Some(EndOfSequence::Other),
        _ => return Err(ParseError::InvalidIndicator(Field::DscEnd)),
    };
    let expansion = match at(f, 10) {
        "" => false,
        "E" => true,
        _ => return Err(ParseError::InvalidIndicator(Field::DscExpansion)),
    };
    Ok(Sentence::Dsc(Dsc {
        talker,
        format_code: dsc_code(at(f, 0), Field::DscFormat)?,
        address: dsc_address(at(f, 1))?,
        category_code: dsc_code(at(f, 2), Field::DscCode)?,
        first_code: dsc_code(at(f, 3), Field::DscCode)?,
        second_code: dsc_code(at(f, 4), Field::DscCode)?,
        position_field: plain_text(at(f, 5), Field::DscPosition)?,
        time_field: plain_text(at(f, 6), Field::DscTime)?,
        distress_mmsi: dsc_address(at(f, 7))?,
        nature_code: dsc_code(at(f, 8), Field::DscCode)?,
        end_of_sequence,
        expansion,
    }))
}

/// DSE: the expansion of a DSC: counts, a flag, the address and pairs of a code and its data
/// (SPEC-0034).
fn decode_dse(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let (total, number) = group_header(at(f, 0), at(f, 1), 9)?;
    let flag = match at(f, 2).as_bytes() {
        [] => None,
        [letter] if letter.is_ascii_uppercase() => Some(char::from(*letter)),
        _ => return Err(ParseError::InvalidIndicator(Field::DseFlag)),
    };
    let address = dsc_address(at(f, 3))?;
    let mut sets = Vec::new();
    for pair in f.get(4..).unwrap_or_default().chunks(2) {
        sets.push(DataSet {
            code: dsc_code(at(pair, 0), Field::DscCode)?,
            data: plain_text(at(pair, 1), Field::Text)?,
        });
    }
    Ok(Sentence::Dse(Dse {
        talker,
        total,
        number,
        flag,
        address,
        sets,
    }))
}

/// ACK: the alarm number (SPEC-0018).
fn decode_ack(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Ack(Ack {
        talker,
        alarm: alarm_number(at(f, 0))?,
    }))
}

/// PGRME: horizontal, vertical and spherical position error, each in metres with its `M`.
fn decode_pgrme(f: &[&str]) -> Result<Sentence, ParseError> {
    for (value, letter) in [(0, 1), (2, 3), (4, 5)] {
        unit(at(f, value), at(f, letter), "M", Field::Error)?;
    }
    Ok(Sentence::Pgrme(Pgrme {
        horizontal: non_negative(at(f, 0), Field::Error)?,
        vertical: non_negative(at(f, 2), Field::Error)?,
        spherical: non_negative(at(f, 4), Field::Error)?,
    }))
}

/// PGRMZ: altitude in feet with `f`, and the fix: 1 none, 2 two-dimensional, 3 three-dimensional.
fn decode_pgrmz(f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 0), at(f, 1), "f", Field::Altitude)?;
    let fix = match at(f, 2) {
        "" => None,
        "1" => Some(FixDimension::NoFix),
        "2" => Some(FixDimension::TwoD),
        "3" => Some(FixDimension::ThreeD),
        _ => return Err(ParseError::InvalidIndicator(Field::Mode)),
    };
    Ok(Sentence::Pgrmz(Pgrmz {
        altitude: number(at(f, 0), Field::Altitude)?.map(|feet| feet * FOOT),
        fix,
    }))
}

/// A status flag of PASHR: one letter or digit, kept as sent.
fn status_flag(text: &str) -> Result<Option<String>, ParseError> {
    match text.len() {
        0 => Ok(None),
        1 if text.bytes().all(|b| b.is_ascii_alphanumeric()) => Ok(Some(text.to_string())),
        _ => Err(ParseError::InvalidIndicator(Field::Status)),
    }
}

/// PASHR: time, true heading and `T`, roll, pitch, heave, three accuracies, two status flags.
fn decode_pashr(f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 1), at(f, 2), "T", Field::Heading)?;
    let accuracy = |index: usize| -> Result<Option<Angle>, ParseError> {
        Ok(non_negative(at(f, index), Field::Accuracy)?.map(Angle::from_degrees))
    };
    Ok(Sentence::Pashr(Pashr {
        time: time(at(f, 0))?,
        heading: angle(at(f, 1), Field::Heading)?,
        roll: signed_angle(at(f, 3), Field::Roll, 180.0)?,
        pitch: signed_angle(at(f, 4), Field::Pitch, 180.0)?,
        heave: number(at(f, 5), Field::Heave)?,
        roll_accuracy: accuracy(6)?,
        pitch_accuracy: accuracy(7)?,
        heading_accuracy: accuracy(8)?,
        aiding: status_flag(at(f, 9))?,
        imu: status_flag(at(f, 10))?,
    }))
}

/// The fields of BWC and BWR, which are the same: time, position, true bearing, magnetic bearing,
/// distance in nautical miles, waypoint and mode. Void when the mode does not say the position is
/// live (SPEC-0008), in which case no other field is read.
fn waypoint_bearing(f: &[&str]) -> Result<Validity<WaypointBearingData>, ParseError> {
    let Some(mode) = optional_mode(at(f, 12)) else {
        return Ok(Validity::Void);
    };
    Ok(Validity::Valid(WaypointBearingData {
        time: time(at(f, 0))?,
        position: position(at(f, 1), at(f, 2), at(f, 3), at(f, 4))?,
        bearing_true: fixed_bearing(at(f, 5), at(f, 6), "T")?,
        bearing_magnetic: fixed_bearing(at(f, 7), at(f, 8), "M")?,
        distance: nautical_miles(at(f, 9), at(f, 10), Field::Distance)?,
        waypoint: waypoint_id(at(f, 11))?,
        mode,
    }))
}

/// BWC: bearing and distance to a waypoint along a great circle.
fn decode_bwc(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Bwc(Bwc {
        talker,
        status: waypoint_bearing(f)?,
    }))
}

/// BWR: the same along a rhumb line.
fn decode_bwr(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Bwr(Bwr {
        talker,
        status: waypoint_bearing(f)?,
    }))
}

/// RMB: status, cross-track error, direction to steer, origin, destination, destination position,
/// range (nautical miles), true bearing, closing velocity (knots), arrival and mode.
///
/// Void when the status is not `A` or the mode does not say the position is live.
fn decode_rmb(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let Some(mode) = optional_mode(at(f, 13)).filter(|_| at(f, 0) == "A") else {
        return Ok(Sentence::Rmb(Rmb {
            talker,
            status: Validity::Void,
        }));
    };
    Ok(Sentence::Rmb(Rmb {
        talker,
        status: Validity::Valid(RmbData {
            cross_track: cross_track(at(f, 1), at(f, 2), None)?,
            origin: waypoint_id(at(f, 3))?,
            destination: waypoint_id(at(f, 4))?,
            destination_position: position(at(f, 5), at(f, 6), at(f, 7), at(f, 8))?,
            range: non_negative(at(f, 9), Field::Range)?.map(|miles| miles * NAUTICAL_MILE),
            bearing: angle(at(f, 10), Field::Bearing)?,
            closing_velocity: number(at(f, 11), Field::ClosingVelocity)?.map(|knots| knots * KNOT),
            arrival: arrival_flag(at(f, 12))?,
            mode,
        }),
    }))
}

/// WPL: latitude, N/S, longitude, E/W and the name.
fn decode_wpl(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Wpl(Wpl {
        talker,
        position: position(at(f, 0), at(f, 1), at(f, 2), at(f, 3))?,
        name: waypoint_id(at(f, 4))?,
    }))
}

/// XTE: status, cycle-lock status, cross-track error, direction to steer, unit and mode.
fn decode_xte(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let mode = optional_mode(at(f, 5)).filter(|_| statuses_allow(at(f, 0), at(f, 1)));
    let Some(mode) = mode else {
        return Ok(Sentence::Xte(Xte {
            talker,
            status: Validity::Void,
        }));
    };
    Ok(Sentence::Xte(Xte {
        talker,
        status: Validity::Valid(XteData {
            cross_track: cross_track(at(f, 2), at(f, 3), Some(at(f, 4)))?,
            mode,
        }),
    }))
}

/// WCV: closing velocity in knots, `N`, waypoint and mode. An empty or missing mode is accepted.
fn decode_wcv(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let Some(mode) = optional_mode(at(f, 3)) else {
        return Ok(Sentence::Wcv(Wcv {
            talker,
            status: Validity::Void,
        }));
    };
    unit(at(f, 0), at(f, 1), "N", Field::ClosingVelocity)?;
    Ok(Sentence::Wcv(Wcv {
        talker,
        status: Validity::Valid(WcvData {
            closing_velocity: number(at(f, 0), Field::ClosingVelocity)?.map(|knots| knots * KNOT),
            waypoint: waypoint_id(at(f, 2))?,
            mode,
        }),
    }))
}

/// `hhmmss` or `hhmmss.ss` as seconds: `hh` up to 99, `mm` and `ss` below 60 (SPEC-0013,
/// Decision 6).
fn duration(text: &str) -> Result<Option<f64>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (text, None),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.len() != 6 || !digits(whole) || fraction.is_some_and(|f| f.is_empty() || !digits(f)) {
        return Err(ParseError::InvalidDuration);
    }
    let part = |range: std::ops::Range<usize>| whole.get(range).and_then(|t| t.parse::<u8>().ok());
    let seconds = text.get(4..).and_then(|t| t.parse::<f64>().ok());
    let (Some(hours), Some(minutes), Some(seconds)) = (part(0..2), part(2..4), seconds) else {
        return Err(ParseError::InvalidDuration);
    };
    if minutes > 59 || !(0.0..60.0).contains(&seconds) {
        return Err(ParseError::InvalidDuration);
    }
    Ok(Some(
        f64::from(hours) * 3600.0 + f64::from(minutes) * 60.0 + seconds,
    ))
}

/// ZTG: UTC time, time remaining and the destination.
fn decode_ztg(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Ztg(Ztg {
        talker,
        time: time(at(f, 0))?,
        time_remaining: duration(at(f, 1))?,
        destination: waypoint_id(at(f, 2))?,
    }))
}

/// AAM: arrival circle, perpendicular, radius in nautical miles, `N` and the waypoint.
fn decode_aam(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Aam(Aam {
        talker,
        arrival_circle_entered: arrival_flag(at(f, 0))?,
        perpendicular_passed: arrival_flag(at(f, 1))?,
        radius: nautical_miles(at(f, 2), at(f, 3), Field::Radius)?,
        waypoint: waypoint_id(at(f, 4))?,
    }))
}

/// One bar in pascal.
const BAR: f64 = 100_000.0;
/// One inch of mercury in pascal (SPEC-0012 Scope).
const INCH_OF_MERCURY: f64 = 3386.389;

/// MDA: pressure in inches of mercury and in bars, air temperature, water temperature, relative
/// humidity, absolute humidity, dew point, wind direction true and magnetic, wind speed in knots
/// and in metres per second (SPEC-0012).
fn decode_mda(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 0), at(f, 1), "I", Field::Pressure)?;
    unit(at(f, 2), at(f, 3), "B", Field::Pressure)?;
    unit(at(f, 10), at(f, 11), "C", Field::Temperature)?;
    unit(at(f, 12), at(f, 13), "T", Field::WindDirection)?;
    unit(at(f, 14), at(f, 15), "M", Field::MagneticWindDirection)?;
    unit(at(f, 16), at(f, 17), "N", Field::WindSpeed)?;
    unit(at(f, 18), at(f, 19), "M", Field::WindSpeed)?;
    let pressure = agreed(
        &[
            reading(at(f, 0), INCH_OF_MERCURY, Field::Pressure)?,
            reading(at(f, 2), BAR, Field::Pressure)?,
        ],
        ParseError::InconsistentPressure,
    )?;
    let air_temperature = temperature(at(f, 4), at(f, 5))?;
    let water_temperature = temperature(at(f, 6), at(f, 7))?;
    let relative_humidity = up_to(at(f, 8), Field::Humidity, 100.0)?.map(|percent| percent / 100.0);
    let absolute_humidity = up_to(at(f, 9), Field::Humidity, 100.0)?.map(|percent| percent / 100.0);
    let dew_point = temperature(at(f, 10), at(f, 11))?;
    let wind_speed = agreed_speed(&[
        reading(at(f, 16), KNOT, Field::WindSpeed)?,
        reading(at(f, 18), 1.0, Field::WindSpeed)?,
    ])?;
    Ok(Sentence::Mda(Mda {
        talker,
        pressure,
        air_temperature,
        water_temperature,
        relative_humidity,
        absolute_humidity,
        dew_point,
        wind_direction_true: angle(at(f, 12), Field::WindDirection)?,
        wind_direction_magnetic: angle(at(f, 14), Field::MagneticWindDirection)?,
        wind_speed,
    }))
}

/// MTA: air temperature, C (SPEC-0012).
fn decode_mta(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Mta(Mta {
        talker,
        temperature: temperature(at(f, 0), at(f, 1))?,
    }))
}

/// VWT: true wind angle 0 to 180, `L` or `R`, speed in knots, m/s and km/h (SPEC-0012).
fn decode_vwt(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let (angle, speed) = relative_wind(f)?;
    Ok(Sentence::Vwt(Vwt {
        talker,
        angle,
        speed,
    }))
}

#[cfg(test)]
mod tests;
