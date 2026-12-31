//! Which field of which NMEA 2000 message fills which path of the store (SPEC-0064).
//!
//! The same shape as the NMEA 0183 table of the parent module: [`ROWS`] is the data, [`entries`] runs the
//! rows of a message. Nothing here reads a clock or does I/O, and nothing panics on any payload.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use engine_api::{Key, Monotonic, Priority, SourceId, Value};

use crate::n2k::typed::{AlertState, AlertTrigger, AlertType, GnssMode};
use engine_api::{DeviceReport, DeviceSays};
use engine_api::{EnginePart, FaultReport, StatusReport};
use geodesy::Angle;
use navcore::store::Report;

use engine_api::CourseReport;
use engine_api::{MobReport, MobSays};

pub(crate) mod j1939;
mod more;
pub(super) mod power;
mod products;

use super::course;
use super::course::memory::Memory;
use super::{Entry, Origin, Read, angle, code, if_live, number, position, wind_angle};
use crate::n2k::Message;
use crate::n2k::typed::MobStatus;
use crate::n2k::typed::{
    DirectionReference, GnssIntegrity, GnssMethod, HumiditySource, PressureSource,
    TemperatureSource, TimeSource, Typed, UtcStamp, WindReference, messages, typed,
};

/// One row of the table: a field of a PGN and the path it fills.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    /// The parameter group number.
    pub pgn: u32,
    /// The field, in words.
    pub field: &'static str,
    /// The Signal K path.
    pub path: &'static str,
    /// How long a value of this path stays fresh.
    pub timeout: Duration,
    /// The place of this message among the NMEA 2000 ones that fill the path; 1 is preferred.
    pub rank: u8,
    read: fn(&Typed) -> Read,
}

const fn row(
    pgn: u32,
    field: &'static str,
    path: &'static str,
    timeout_seconds: u64,
    rank: u8,
    read: fn(&Typed) -> Read,
) -> Row {
    Row {
        pgn,
        field,
        path,
        timeout: Duration::from_secs(timeout_seconds),
        rank,
        read,
    }
}

/// Milliseconds since 1970; a leap second has none, as for NMEA 0183.
fn datetime(utc: UtcStamp) -> Read {
    const DAY: f64 = 86_400.0;
    let (Some(days), Some(seconds)) = (utc.days, utc.seconds.filter(|&s| s < DAY)) else {
        return Read::Absent;
    };
    // A value that is a whole millisecond on the wire may be a little less in binary.
    let milliseconds = (seconds * 1000.0 + 1e-6).floor();
    #[allow(clippy::cast_possible_truncation)] // 0 to 86 399 999.
    Read::Value(Value::Time(
        i64::from(days) * 86_400_000 + milliseconds as i64,
    ))
}

/// Seconds that local time is ahead of UTC (SPEC-0168). One that no zone has, below -12 h or above
/// +14 h, is none.
fn zone_offset(seconds: Option<f64>) -> Read {
    number(seconds.filter(|s| (-43_200.0..=50_400.0).contains(s)))
}

/// A row's reader: the value of one typed message.
macro_rules! read {
    ($variant:ident, |$v:ident| $value:expr) => {
        |message| match message {
            Typed::$variant($v) => $value,
            _ => Read::Absent,
        }
    };
}

/// The table of SPEC-0064.
#[rustfmt::skip]
pub const ROWS: &[Row] = &[
    row(129029, "position", "navigation.position", 5, 1, read!(GnssPosition, |v| if_live(fix_is_live(v.method), position(v.position)))),
    row(129025, "position", "navigation.position", 5, 2, read!(PositionRapid, |v| position(v.position))),
    row(129029, "date and time", "navigation.datetime", 5, 1, read!(GnssPosition, |v| if_live(fix_is_live(v.method), datetime(v.utc)))),
    row(126992, "date and time", "navigation.datetime", 5, 2, read!(SystemTime, |v| if v.source == Some(TimeSource::LocalCrystalClock) { Read::Absent } else { datetime(v.utc) })),
    row(129033, "date and time", "navigation.datetime", 5, 3, read!(TimeDate, |v| datetime(v.utc))),
    row(129033, "local offset", "environment.time.timezoneOffset", 5, 1, read!(TimeDate, |v| zone_offset(v.local_offset))),
    row(129026, "SOG", "navigation.speedOverGround", 5, 1, read!(CogSog, |v| number(v.speed))),
    row(129026, "COG, reference true", "navigation.courseOverGroundTrue", 5, 1, read!(CogSog, |v| referenced(v.reference, DirectionReference::True, v.course))),
    row(129026, "COG, reference magnetic", "navigation.courseOverGroundMagnetic", 5, 1, read!(CogSog, |v| referenced(v.reference, DirectionReference::Magnetic, v.course))),
    row(129029, "satellites", "navigation.gnss.satellites", 10, 1, read!(GnssPosition, |v| number(v.satellites))),
    row(129029, "HDOP", "navigation.gnss.horizontalDilution", 10, 1, read!(GnssPosition, |v| number(v.hdop))),
    row(129539, "HDOP", "navigation.gnss.horizontalDilution", 10, 2, read!(GnssDops, |v| number(v.hdop))),
    row(129539, "VDOP", "navigation.gnss.verticalDilution", 10, 1, read!(GnssDops, |v| number(v.vdop))),
    row(129539, "actual mode", "navigation.gnss.fixDimension", 10, 1, read!(GnssDops, |v| mode_dimension(v.actual_mode))),
    row(129029, "PDOP", "navigation.gnss.positionDilution", 10, 1, read!(GnssPosition, |v| number(v.pdop))),
    row(129029, "altitude", "navigation.gnss.antennaAltitude", 10, 1, read!(GnssPosition, |v| if_live(fix_is_live(v.method), number(v.altitude)))),
    row(129029, "geoidal separation", "navigation.gnss.geoidalSeparation", 10, 1, read!(GnssPosition, |v| number(v.geoidal_separation))),
    row(129029, "method", "navigation.gnss.methodQuality", 5, 1, read!(GnssPosition, |v| method_word_of(v.method))),
    row(129029, "integrity", "navigation.gnss.integrity", 5, 1, read!(GnssPosition, |v| integrity_word(v.integrity))),
    row(127250, "heading, reference true", "navigation.headingTrue", 2, 1, read!(Heading, |v| referenced(v.reference, DirectionReference::True, v.heading))),
    row(127250, "heading, reference magnetic", "navigation.headingMagnetic", 2, 1, read!(Heading, |v| referenced(v.reference, DirectionReference::Magnetic, corrected(v.heading, v.deviation)))),
    row(127250, "deviation", "navigation.magneticDeviation", 2, 1, read!(Heading, |v| angle(v.deviation))),
    row(127258, "variation", "navigation.magneticVariation", 5, 1, read!(MagneticVariation, |v| angle(v.variation))),
    row(127250, "variation", "navigation.magneticVariation", 5, 2, read!(Heading, |v| angle(v.variation))),
    row(127251, "rate", "navigation.rateOfTurn", 2, 1, read!(RateOfTurn, |v| number(v.rate))),
    row(127257, "yaw", "navigation.attitude.yaw", 2, 1, read!(Attitude, |v| angle(v.yaw))),
    row(127257, "pitch", "navigation.attitude.pitch", 2, 1, read!(Attitude, |v| angle(v.pitch))),
    row(127257, "roll", "navigation.attitude.roll", 2, 1, read!(Attitude, |v| angle(v.roll))),
    row(127245, "position, rudder 0", "steering.rudderAngle", 2, 1, read!(Rudder, |v| if v.instance == Some(0) { angle(v.position) } else { Read::Absent })),
    row(130576, "port trim tab", "steering.trimTab.port", 5, 1, read!(SmallCraftStatus, |v| number(v.port_trim_tab))),
    row(130576, "starboard trim tab", "steering.trimTab.starboard", 5, 1, read!(SmallCraftStatus, |v| number(v.starboard_trim_tab))),
    row(128259, "speed through water", "navigation.speedThroughWater", 2, 1, read!(Speed, |v| number(v.through_water))),
    row(128275, "total", "navigation.log", 30, 1, read!(DistanceLog, |v| number(v.total))),
    row(128275, "trip", "navigation.trip.log", 30, 1, read!(DistanceLog, |v| number(v.trip))),
    row(128267, "depth", "environment.depth.belowTransducer", 5, 1, read!(WaterDepth, |v| number(v.depth))),
    row(128267, "depth and offset to the surface", "environment.depth.belowSurface", 5, 1, read!(WaterDepth, |v| number(v.depth.zip(to_surface(v.offset)).map(|(depth, offset)| depth + offset)))),
    row(128267, "depth and offset to the keel", "environment.depth.belowKeel", 5, 1, read!(WaterDepth, |v| number(v.depth.zip(to_keel(v.offset)).map(|(depth, offset)| depth - offset)))),
    row(128267, "offset to the surface", "environment.depth.surfaceToTransducer", 5, 1, read!(WaterDepth, |v| number(to_surface(v.offset)))),
    row(128267, "offset to the keel", "environment.depth.transducerToKeel", 5, 1, read!(WaterDepth, |v| number(to_keel(v.offset)))),
    row(128259, "speed over ground", "navigation.speedOverGround", 5, 2, read!(Speed, |v| number(v.over_ground))),
    row(130306, "angle, apparent", "environment.wind.angleApparent", 2, 1, read!(Wind, |v| if v.reference == Some(WindReference::Apparent) { wind_angle(v.angle) } else { Read::Absent })),
    row(130306, "speed, apparent", "environment.wind.speedApparent", 2, 1, read!(Wind, |v| if v.reference == Some(WindReference::Apparent) { number(v.speed) } else { Read::Absent })),
    row(130306, "angle, true (water or boat referenced)", "environment.wind.angleTrueWater", 2, 1, read!(Wind, |v| if matches!(v.reference, Some(WindReference::TrueWater | WindReference::TrueBoat)) { wind_angle(v.angle) } else { Read::Absent })),
    row(130306, "speed, true (water or boat referenced)", "environment.wind.speedTrue", 2, 1, read!(Wind, |v| if matches!(v.reference, Some(WindReference::TrueWater | WindReference::TrueBoat)) { number(v.speed) } else { Read::Absent })),
    row(130306, "speed, ground referenced (true or magnetic north)", "environment.wind.speedOverGround", 2, 1, read!(Wind, |v| if matches!(v.reference, Some(WindReference::TrueNorth | WindReference::MagneticNorth)) { number(v.speed) } else { Read::Absent })),
    row(130306, "direction, true north", "environment.wind.directionTrue", 2, 1, read!(Wind, |v| if v.reference == Some(WindReference::TrueNorth) { angle(v.angle) } else { Read::Absent })),
    row(130306, "direction, magnetic north", "environment.wind.directionMagnetic", 2, 1, read!(Wind, |v| if v.reference == Some(WindReference::MagneticNorth) { angle(v.angle) } else { Read::Absent })),
    row(130316, "temperature, source sea", "environment.water.temperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::Sea) { number(v.temperature) } else { Read::Absent })),
    row(130316, "temperature, source outside", "environment.outside.temperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::Outside) { number(v.temperature) } else { Read::Absent })),
    row(130316, "temperature, source dew point", "environment.outside.dewPointTemperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::DewPoint) { number(v.temperature) } else { Read::Absent })),
    row(130312, "temperature, source sea", "environment.water.temperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::Sea) { number(v.actual) } else { Read::Absent })),
    row(130312, "temperature, source outside", "environment.outside.temperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::Outside) { number(v.actual) } else { Read::Absent })),
    row(130312, "temperature, source dew point", "environment.outside.dewPointTemperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::DewPoint) { number(v.actual) } else { Read::Absent })),
    row(130311, "temperature, source sea", "environment.water.temperature", 60, 3, read!(Environment, |v| if v.temperature_source == Some(TemperatureSource::Sea) { number(v.temperature) } else { Read::Absent })),
    row(130311, "temperature, source outside", "environment.outside.temperature", 60, 3, read!(Environment, |v| if v.temperature_source == Some(TemperatureSource::Outside) { number(v.temperature) } else { Read::Absent })),
    row(130311, "temperature, source dew point", "environment.outside.dewPointTemperature", 60, 3, read!(Environment, |v| if v.temperature_source == Some(TemperatureSource::DewPoint) { number(v.temperature) } else { Read::Absent })),
    row(130310, "water temperature", "environment.water.temperature", 60, 4, read!(EnvironmentObsolete, |v| number(v.water_temperature))),
    row(130310, "air temperature", "environment.outside.temperature", 60, 4, read!(EnvironmentObsolete, |v| number(v.air_temperature))),
    row(130313, "humidity, source outside", "environment.outside.relativeHumidity", 60, 1, read!(Humidity, |v| if v.source == Some(HumiditySource::Outside) { number(v.actual) } else { Read::Absent })),
    row(130311, "humidity, source outside", "environment.outside.relativeHumidity", 60, 2, read!(Environment, |v| if v.humidity_source == Some(HumiditySource::Outside) { number(v.humidity) } else { Read::Absent })),
    row(130314, "pressure, source atmospheric", "environment.outside.pressure", 60, 1, read!(Pressure, |v| if v.source == Some(PressureSource::Atmospheric) { number(v.pressure) } else { Read::Absent })),
    row(130311, "atmospheric pressure", "environment.outside.pressure", 60, 2, read!(Environment, |v| number(v.pressure))),
    row(130310, "atmospheric pressure", "environment.outside.pressure", 60, 3, read!(EnvironmentObsolete, |v| number(v.pressure))),
    row(129291, "set, reference true", "environment.current.setTrue", 5, 1, read!(SetAndDrift, |v| referenced(v.reference, DirectionReference::True, v.set))),
    row(129291, "set, reference magnetic", "environment.current.setMagnetic", 5, 1, read!(SetAndDrift, |v| referenced(v.reference, DirectionReference::Magnetic, v.set))),
    row(129291, "drift", "environment.current.drift", 5, 1, read!(SetAndDrift, |v| number(v.drift))),
    row(128000, "leeway", "navigation.leewayAngle", 2, 1, read!(Leeway, |v| angle(v.leeway))),
    row(127252, "heave", "environment.heave", 2, 1, read!(Heave, |v| number(v.heave))),
    row(130316, "temperature, source engine room", "environment.inside.engineRoom.temperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::EngineRoom) { number(v.temperature) } else { Read::Absent })),
    row(130316, "temperature, source main cabin", "environment.inside.mainCabin.temperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::MainCabin) { number(v.temperature) } else { Read::Absent })),
    row(130316, "temperature, source refrigeration", "environment.inside.refrigerator.temperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::Refrigeration) { number(v.temperature) } else { Read::Absent })),
    row(130316, "temperature, source heating", "environment.inside.heating.temperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::HeatingSystem) { number(v.temperature) } else { Read::Absent })),
    row(130316, "temperature, source freezer", "environment.inside.freezer.temperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::Freezer) { number(v.temperature) } else { Read::Absent })),
    row(130316, "temperature, source apparent wind chill", "environment.outside.apparentWindChillTemperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::ApparentWindChill) { number(v.temperature) } else { Read::Absent })),
    row(130316, "temperature, source theoretical wind chill", "environment.outside.theoreticalWindChillTemperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::TheoreticalWindChill) { number(v.temperature) } else { Read::Absent })),
    row(130316, "temperature, source heat index", "environment.outside.heatIndexTemperature", 60, 1, read!(TemperatureExtended, |v| if v.source == Some(TemperatureSource::HeatIndex) { number(v.temperature) } else { Read::Absent })),
    row(130312, "temperature, source engine room", "environment.inside.engineRoom.temperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::EngineRoom) { number(v.actual) } else { Read::Absent })),
    row(130312, "temperature, source main cabin", "environment.inside.mainCabin.temperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::MainCabin) { number(v.actual) } else { Read::Absent })),
    row(130312, "temperature, source refrigeration", "environment.inside.refrigerator.temperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::Refrigeration) { number(v.actual) } else { Read::Absent })),
    row(130312, "temperature, source heating", "environment.inside.heating.temperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::HeatingSystem) { number(v.actual) } else { Read::Absent })),
    row(130312, "temperature, source freezer", "environment.inside.freezer.temperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::Freezer) { number(v.actual) } else { Read::Absent })),
    row(130312, "temperature, source apparent wind chill", "environment.outside.apparentWindChillTemperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::ApparentWindChill) { number(v.actual) } else { Read::Absent })),
    row(130312, "temperature, source theoretical wind chill", "environment.outside.theoreticalWindChillTemperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::TheoreticalWindChill) { number(v.actual) } else { Read::Absent })),
    row(130312, "temperature, source heat index", "environment.outside.heatIndexTemperature", 60, 2, read!(Temperature, |v| if v.source == Some(TemperatureSource::HeatIndex) { number(v.actual) } else { Read::Absent })),
];

/// The offset of a 128267 when it is to the surface: positive.
fn to_surface(offset: Option<f64>) -> Option<f64> {
    offset.filter(|offset| *offset > 0.0)
}

/// The offset of a 128267 when it is to the keel, without its sign.
fn to_keel(offset: Option<f64>) -> Option<f64> {
    offset.filter(|offset| *offset < 0.0).map(f64::abs)
}

/// How the name of every source of a connection starts.
pub(super) fn source_prefix(origin: &Origin) -> String {
    format!("nmea2000:{}:", origin.as_str())
}

/// How the names of the sources of this sender start.
pub(super) fn own_prefix(origin: &Origin) -> String {
    format!("{}{}", source_prefix(origin), origin.sender_part())
}

/// What of a device an alert is about: its system, sub-system, instance, index and data source.
fn about(system: [Option<u8>; 2], source: [Option<u8>; 2], name: Option<u64>) -> String {
    let number = |n: Option<u8>| n.map_or_else(|| "-".to_owned(), |n| n.to_string());
    let [system, sub_system] = system.map(number);
    let [instance, index] = source.map(number);
    let name = name.map_or_else(|| "-".to_owned(), |name| format!("{name:x}"));
    format!("{system}/{sub_system}/{instance}/{index}/{name}")
}

/// The instance of a message that can come from several sensors of one device.
fn instance(message: &Typed) -> Option<u8> {
    match message {
        Typed::Temperature(v) => v.instance,
        Typed::TemperatureExtended(v) => v.instance,
        Typed::Humidity(v) => v.instance,
        Typed::Pressure(v) => v.instance,
        _ => power::instance(message).or_else(|| more::instance(message)),
    }
}

/// Whether messages of this PGN can fill a path of the store.
pub(crate) fn fills_paths(pgn: u32) -> bool {
    power::PGNS.contains(&pgn)
        || more::PGNS.contains(&pgn)
        || j1939::PGNS.contains(&pgn)
        || ROWS.iter().any(|row| row.pgn == pgn)
}

/// How long a GNSS device's "not live" method voids its other position messages.
const NOT_LIVE_FOR: Duration = Duration::from_secs(10);

/// The bytes of PGN 127233 up to the end of its status.
const MOB_STATUS_END: usize = 6;

/// ISO address claim, which says which device is at an address.
pub const ADDRESS_CLAIM: u32 = 60_928;

/// The device of the bus that the engine is (SPEC-0190).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnDevice {
    /// Its NAME; `None` while it has not joined.
    pub name: Option<u64>,
    /// The addresses it holds.
    pub addresses: Vec<u8>,
}

/// The address that a device uses to say it could not claim one; 255 is everybody.
const NO_ADDRESS: u8 = 254;

/// How many names one connection keeps: two whole buses (SPEC-0081, Decision 3).
const MAX_NAMES: usize = 512;

/// Who sent a message: the device of that NAME, or one known only by its address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Device {
    Address(u8),
    Name(u64),
}

impl std::fmt::Display for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Address(address) => write!(f, "{address}"),
            Self::Name(name) => write!(f, "n{name:016x}"),
        }
    }
}

/// Maps the messages of one connection. It remembers the name of the device at each address
/// (SPEC-0081) and which devices last said their fix is not live.
#[derive(Debug)]
pub struct Mapper {
    origin: Origin,
    names: BTreeMap<u8, u64>,
    seen: BTreeSet<u64>,
    not_live: BTreeMap<Device, Monotonic>,
    /// The engine that each device last named, in NMEA 2000 (SPEC-0196).
    engines: BTreeMap<Device, Option<u8>>,
    /// What completes a course (SPEC-0085).
    memory: Memory<Device>,
    /// The device of the bus that the engine is (SPEC-0190).
    own: OwnDevice,
    /// What each device says it is.
    products: BTreeMap<Device, products::Product>,
}

impl Mapper {
    /// A mapper for one connection.
    pub fn new(origin: Origin) -> Self {
        Self {
            origin,
            names: BTreeMap::new(),
            seen: BTreeSet::new(),
            not_live: BTreeMap::new(),
            engines: BTreeMap::new(),
            memory: Memory::default(),
            own: OwnDevice::default(),
            products: BTreeMap::new(),
        }
    }

    /// The source of a message that stands for its device as a whole.
    pub(crate) fn source(&self, message: &Message) -> SourceId {
        let prefix = own_prefix(&self.origin);
        let device = self.device(message.source);
        SourceId::new(&format!("{prefix}{device}:{}", message.pgn))
    }

    /// Says which device of the bus the engine is.
    pub fn set_own(&mut self, own: &OwnDevice) {
        if self.own != *own {
            self.own = own.clone();
        }
    }

    /// Whether the engine said this: a claim of its NAME, or anything else from an address it holds.
    pub fn is_own(&self, message: &Message) -> bool {
        if message.pgn == ADDRESS_CLAIM {
            let name = <[u8; 8]>::try_from(message.data.as_slice()).map(u64::from_le_bytes);
            return self.own.name.is_some() && name.ok() == self.own.name;
        }
        self.own.addresses.contains(&message.source)
    }

    /// What a message says of one of its sender's alerts (SPEC-0111). `None` for any other message
    /// and for one that names no alert.
    pub fn device_alert(&self, message: &Message) -> Option<DeviceReport> {
        // Every message passes here: only these two are decoded for it.
        if !matches!(message.pgn, 126_983 | 126_985) {
            return None;
        }
        let (about, number, says) = match typed(message.pgn, &message.data)? {
            Typed::Alert(v) => {
                let id = v.id;
                let about = about(
                    [id.system, id.sub_system],
                    [id.data_source_instance, id.data_source_index],
                    id.data_source,
                );
                let says = match v.state {
                    _ if v.trigger == Some(AlertTrigger::Test) => DeviceSays::Nothing,
                    Some(
                        state @ (AlertState::Active
                        | AlertState::Silenced
                        | AlertState::Acknowledged
                        | AlertState::AwaitingAcknowledge),
                    ) => DeviceSays::Active {
                        priority: match id.alert_type {
                            Some(AlertType::EmergencyAlarm) => Priority::Emergency,
                            Some(AlertType::Alarm) => Priority::Alarm,
                            Some(AlertType::Caution) => Priority::Caution,
                            Some(AlertType::Warning) | None => Priority::Warning,
                        },
                        text: None,
                        acknowledged: state == AlertState::Acknowledged
                            || v.acknowledged == Some(true),
                    },
                    Some(AlertState::Normal | AlertState::Disabled) => DeviceSays::Over,
                    None => DeviceSays::Nothing,
                };
                (about, id.alert_id?, says)
            }
            Typed::AlertText(v) => {
                let about = about(
                    [v.system, v.sub_system],
                    [v.data_source_instance, v.data_source_index],
                    v.data_source,
                );
                let says = v
                    .description
                    .filter(|text| !text.is_empty())
                    .map_or(DeviceSays::Nothing, DeviceSays::Text);
                (about, v.alert_id?, says)
            }
            _ => return None,
        };
        let device = format!(
            "{}{}",
            own_prefix(&self.origin),
            self.device(message.source)
        );
        Some(DeviceReport {
            device,
            about,
            number: u32::from(number),
            says,
        })
    }

    /// What a man overboard notification says (SPEC-0114); `None` for any other message.
    pub fn man_overboard(message: &Message) -> Option<MobReport> {
        // A message too short to reach its status says nothing, and is no emergency.
        if message.data.len() < MOB_STATUS_END {
            return None;
        }
        let Typed::ManOverboard(v) = typed(message.pgn, &message.data)? else {
            return None;
        };
        let says = match v.status {
            Some(MobStatus::TestMode) => MobSays::Test,
            Some(MobStatus::NotActive) => MobSays::Over,
            // Also with no state: somebody may be in the water.
            Some(MobStatus::EmitterActivated | MobStatus::ManualButton) | None => {
                MobSays::Overboard
            }
        };
        Some(MobReport {
            emitter: v.emitter_id,
            says,
            position: v.position,
        })
    }

    /// The device of a message that gives the status words of an engine or its transmission, and
    /// what they say (SPEC-0112). `None` for any other message, without an instance and when it gives
    /// no status word.
    pub fn status(&self, message: &Message) -> Option<(String, StatusReport)> {
        let (part, instance, words) = match typed(message.pgn, &message.data)? {
            Typed::EngineDynamic(v) => (
                EnginePart::Engine,
                v.instance,
                [v.status1.map(|s| s.bits()), v.status2.map(|s| s.bits())],
            ),
            Typed::Transmission(v) => (
                EnginePart::Transmission,
                v.instance,
                // A byte with every bit set is one that is not given.
                [
                    v.status
                        .map(|s| s.bits())
                        .filter(|&bits| bits != u8::MAX)
                        .map(u16::from),
                    None,
                ],
            ),
            _ => return None,
        };
        // A word with every bit set is one that is not given.
        let words = words.map(|word| word.filter(|&word| word != u16::MAX));
        if words == [None, None] {
            return None;
        }
        let device = format!(
            "{}{}",
            own_prefix(&self.origin),
            self.device(message.source)
        );
        let report = StatusReport {
            part,
            instance: instance?,
            words,
        };
        Some((device, report))
    }

    /// The sender of a message about the course, a device of this connection, and what it says
    /// (SPEC-0085). `None` for a message that is not about a course. The waypoint names and the time of
    /// a fix that complete a later course are taken note of.
    pub fn course(&mut self, message: &Message, at: Monotonic) -> Option<(SourceId, CourseReport)> {
        let value = typed(message.pgn, &message.data)?;
        let device = self.device(message.source);
        match &value {
            Typed::RouteInformation(_) => self.memory.list(device, &value),
            Typed::GnssPosition(v) if fix_is_live(v.method) => {
                self.memory.fix(v.utc.unix_seconds(), at);
            }
            _ => {}
        }
        let mut says = course::says_n2k(&value)?;
        if let (Typed::NavigationData(d), Some(says)) = (&value, says.as_mut()) {
            self.memory.complete(device, d, at, says);
        }
        let prefix = own_prefix(&self.origin);
        let sender = SourceId::new(&format!("{prefix}{}", self.device(message.source)));
        let source = self.source(message);
        Some((sender, CourseReport { source, says }))
    }

    fn device(&self, address: u8) -> Device {
        self.names
            .get(&address)
            .map_or(Device::Address(address), |&name| Device::Name(name))
    }

    /// Takes note of an address claim (SPEC-0081). Any other message changes nothing. Gives how the
    /// names of the sources start that are no longer anybody's: their values are to be taken out.
    #[must_use]
    pub fn claim(&mut self, message: &Message) -> Vec<String> {
        if message.pgn != ADDRESS_CLAIM {
            return Vec::new();
        }
        let address = message.source;
        let before = self.device(address);
        let held = self.names.clone();
        self.hear(address, &message.data);
        let after = self.device(address);
        let mut gone = Vec::new();
        if before != after {
            self.memory.forget(before);
            self.hand_over(before, after);
            gone.push(before);
        }
        // A claim from no address also takes the name from where it was.
        if address >= NO_ADDRESS {
            for (&other, &name) in &held {
                if self.names.get(&other) != Some(&name) {
                    self.memory.forget(Device::Name(name));
                    self.hand_over(Device::Name(name), Device::Address(other));
                    gone.push(Device::Name(name));
                }
            }
        }
        // A name that only moved to another address keeps its sources.
        gone.retain(|device| match device {
            Device::Name(name) => !self.names.values().any(|held| held == name),
            Device::Address(_) => true,
        });
        let prefix = own_prefix(&self.origin);
        gone.iter()
            .flat_map(|device| [format!("{prefix}{device}:"), format!("{prefix}{device}.")])
            .collect()
    }

    /// The engine of the J1939 messages of `address`: the one its device names, else by the address
    /// (SPEC-0196).
    fn j1939_engine(&self, address: u8) -> u8 {
        self.engines
            .get(&self.device(address))
            .copied()
            .flatten()
            .unwrap_or_else(|| j1939::instance_of_address(address))
    }

    /// Notes the engine a device names; one that names several names none.
    fn note_engine(&mut self, device: Device, instance: u8) {
        if instance >= power::INSTANCES
            || (self.engines.len() >= MAX_NAMES && !self.engines.contains_key(&device))
        {
            return;
        }
        let named = self.engines.entry(device).or_insert(Some(instance));
        if *named != Some(instance) {
            *named = None;
        }
    }

    /// The device of a J1939 message that lists fault codes, and what it lists (SPEC-0196).
    pub fn faults(&self, message: &Message) -> Option<(String, FaultReport)> {
        if message.pgn != j1939::FAULTS {
            return None;
        }
        let Typed::Message(messages::Message::ActiveTroubleCodes(codes)) =
            typed(message.pgn, &message.data)?
        else {
            return None;
        };
        let device = format!(
            "{}{}",
            own_prefix(&self.origin),
            self.device(message.source)
        );
        let instance = self.j1939_engine(message.source);
        Some((device, j1939::faults(&codes, message.source, instance)?))
    }

    /// What was said at an address stays said, of whoever is there now. An address's word goes to
    /// the name that claims it; a name keeps its own and leaves a copy behind.
    fn hand_over(&mut self, before: Device, after: Device) {
        if let Device::Address(_) = before
            && let Some(product) = self.products.remove(&before)
        {
            self.products.entry(after).or_insert(product);
        }
        if let Device::Address(_) = before
            && let Some(engine) = self.engines.remove(&before)
        {
            self.engines.entry(after).or_insert(engine);
        }
        let said = match before {
            Device::Address(_) => self.not_live.remove(&before),
            Device::Name(_) => self.not_live.get(&before).copied(),
        };
        if let Some(said) = said {
            let kept = self.not_live.entry(after).or_insert(said);
            *kept = (*kept).max(said);
        }
    }

    /// Who is at `address` after it sent this claim.
    fn hear(&mut self, address: u8, payload: &[u8]) {
        // Whoever was at the address is not there any more.
        self.names.remove(&address);
        let Some(Typed::AddressClaim(claim)) = typed(ADDRESS_CLAIM, payload) else {
            return;
        };
        // All ones is the bus's "no value", which the decoder gives as sent.
        let Some(name) = claim.name.filter(|name| *name != u64::MAX) else {
            return;
        };
        self.names.retain(|_, held| *held != name);
        if address >= NO_ADDRESS || (!self.seen.contains(&name) && self.seen.len() >= MAX_NAMES) {
            return;
        }
        self.seen.insert(name);
        self.names.insert(address, name);
    }

    /// What the store is told for one message received at `at`: one entry for each row of its PGN whose
    /// field is present, and one for each path of an engine, tank or battery (SPEC-0092).
    pub fn entries(&mut self, message: &Message, at: Monotonic) -> Vec<Entry> {
        let Some(value) = typed(message.pgn, &message.data) else {
            return Vec::new();
        };
        let sender = self.device(message.source);
        if let Typed::GnssPosition(v) = &value
            && v.method.is_some()
        {
            if fix_is_live(v.method) {
                self.not_live.remove(&sender);
            } else {
                self.not_live.insert(sender, at);
            }
        }
        match &value {
            Typed::EngineRapid(v) => v.instance,
            Typed::EngineDynamic(v) => v.instance,
            Typed::Transmission(v) => v.instance,
            _ => None,
        }
        .into_iter()
        .for_each(|instance| self.note_engine(sender, instance));
        // 126992, 129025 and 129026 carry no quality of their own: the device's GNSS method speaks for
        // them.
        let voided = matches!(message.pgn, 126_992 | 129_025 | 129_026)
            && self
                .not_live
                .get(&sender)
                .is_some_and(|&said| at.since(said) <= NOT_LIVE_FOR);
        let j1939: Vec<(Cow<'static, str>, Read)> = match &value {
            Typed::Message(found) => j1939::values(found),
            _ => Vec::new(),
        }
        .into_iter()
        .map(|(field, read)| {
            let engine = self.j1939_engine(message.source);
            (
                Cow::Owned(format!("propulsion.engine{engine}.{field}")),
                read,
            )
        })
        .collect();
        let engine = (!j1939.is_empty()).then(|| self.j1939_engine(message.source));
        let device = match engine.or_else(|| instance(&value)) {
            Some(instance) => format!("{sender}.{instance}"),
            None => sender.to_string(),
        };
        let prefix = own_prefix(&self.origin);
        let source = SourceId::new(&format!("{prefix}{device}:{}", message.pgn));
        let rows = ROWS
            .iter()
            .filter(|row| row.pgn == message.pgn)
            .map(|row| (Cow::Borrowed(row.path), (row.read)(&value)));
        let power = power::values(&value)
            .into_iter()
            .chain(more::values(&value))
            .map(|(path, read)| (Cow::Owned(path), read));
        rows.chain(power)
            .chain(j1939)
            .filter_map(|(path, read)| {
                let report = match read {
                    Read::Absent => return None,
                    Read::Value(value) if !voided => Report::good(value),
                    Read::Value(_) | Read::NotLive => Report::NoValidData,
                };
                Some(Entry {
                    key: Key::own(&path).ok()?,
                    source: source.clone(),
                    report,
                })
            })
            .collect()
    }
}

/// An angle that means something only with its north reference.
fn referenced(
    reference: Option<DirectionReference>,
    wanted: DirectionReference,
    value: impl IntoRead,
) -> Read {
    if reference == Some(wanted) {
        value.into_read()
    } else {
        Read::Absent
    }
}

trait IntoRead {
    fn into_read(self) -> Read;
}

impl IntoRead for Option<Angle> {
    fn into_read(self) -> Read {
        angle(self)
    }
}

impl IntoRead for Read {
    fn into_read(self) -> Read {
        self
    }
}

/// A compass reading plus its deviation (east positive), in [0, 2 pi).
fn corrected(heading: Option<Angle>, deviation: Option<Angle>) -> Read {
    let deviation = deviation.map_or(0.0, Angle::radians);
    number(heading.map(|h| (h.radians() + deviation).rem_euclid(std::f64::consts::TAU)))
}

/// Whether the method says the position is measured now, not estimated, typed in or simulated.
fn fix_is_live(method: Option<GnssMethod>) -> bool {
    matches!(
        method,
        Some(
            GnssMethod::GnssFix
                | GnssMethod::DgnssFix
                | GnssMethod::PreciseGnss
                | GnssMethod::RtkFixed
                | GnssMethod::RtkFloat
        )
    )
}

fn method_word_of(method: Option<GnssMethod>) -> Read {
    let Some(method) = method else {
        return Read::Absent;
    };
    code(match method {
        GnssMethod::NoGnss => "no GPS",
        GnssMethod::GnssFix => "GNSS Fix",
        GnssMethod::DgnssFix => "DGNSS fix",
        GnssMethod::PreciseGnss => "Precise GNSS",
        GnssMethod::RtkFixed => "RTK fixed integer",
        GnssMethod::RtkFloat => "RTK float",
        GnssMethod::Estimated => "Estimated (DR) mode",
        GnssMethod::Manual => "Manual input",
        GnssMethod::Simulate => "Simulator mode",
        // No word says it, and the word held before no longer holds.
        GnssMethod::Unrecognised => return Read::NotLive,
    })
}

/// 2D or 3D, as the receiver says it works; one dimension and "automatic" are neither.
fn mode_dimension(mode: Option<GnssMode>) -> Read {
    match mode {
        None => Read::Absent,
        Some(GnssMode::TwoD) => code("2D"),
        Some(GnssMode::ThreeD) => code("3D"),
        Some(GnssMode::OneD | GnssMode::Auto) => Read::NotLive,
    }
}

fn integrity_word(integrity: Option<GnssIntegrity>) -> Read {
    let Some(integrity) = integrity else {
        return Read::Absent;
    };
    code(match integrity {
        GnssIntegrity::NoChecking => "no Integrity checking",
        GnssIntegrity::Safe => "Safe",
        GnssIntegrity::Caution => "Caution",
        GnssIntegrity::Unsafe => "Unsafe",
    })
}

#[cfg(test)]
mod tests;
