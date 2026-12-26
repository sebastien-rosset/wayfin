//! Typed values for the navigation PGNs (SPEC-0028) and the groups that follow them.
//!
//! `pgn::decode` reads the fields; this file names them, checks their ranges and turns the lookups
//! the code needs into enums. Anything absent, unknown or out of range is `None`, never zero.

use core::f64::consts::PI;

use geodesy::{Angle, Position};

use super::pgn::{Decoded, Value, decode};

mod ac_quantities;
mod ais;
mod ais_binary;
mod ais_extra;
mod ais_other;
mod ais_static;
mod alerts;
mod chargers;
mod control;
mod drive;
mod electrical;
mod environment;
mod gnss;
pub mod messages;
mod motion;
mod navigation;
mod network;
mod power;
mod route;
mod satellites;
pub(crate) use satellites::ais_cut;
mod stations;
mod steering;
mod switches;
mod texts;
mod trip;
mod windlass;

pub use ac_quantities::{
    AcBasicQuantities, AcEnergy, AcPart, AcReactivePower, AcRealPower, AcSource,
    PowerFactorDirection,
};
pub use ais::{AisClassAPosition, AisClassBPosition, AisTransceiver};
pub use ais_binary::{AisApplicationData, AisBinary, AisBinaryAddressee};
pub use ais_extra::{AisAtonReport, AisClassBExtended, AisDimensions};
pub use ais_other::{AisAddressedSafety, AisLongRange, AisSafetyBroadcast, AisSarPosition};
pub use ais_static::{
    AisClassAStatic, AisClassBStaticA, AisClassBStaticB, AisHeader, AisUtcReport,
};
pub use alerts::{
    Alert, AlertConfiguration, AlertId, AlertResponse, AlertResponseCommand, AlertState,
    AlertThreshold, AlertThresholdStatus, AlertTrigger, AlertValue, ThresholdParameter,
    ValueParameter,
};
pub use chargers::{
    AgsConfiguration, AgsMode, AgsOperatingState, AgsStatus, BatteryChemistry,
    BatteryConfiguration, BatteryType, ChargerConfiguration, ChargerMode, ChargerState,
    ChargerStatus, ChargingAlgorithm, DeviceTemperature, GeneratorOffReason, GeneratorOnReason,
    GeneratorState, InverterConfiguration, InverterMode, InverterState, InverterStatus,
};
pub use control::{HeadingTrackControl, SteeringMode, TurnMode};
pub use drive::{
    ElectricDriveInformation, ElectricDriveStatus, EnergyStorageInformation, EnergyStorageStatus,
};
pub use electrical::{
    AcInputLine, AcInputStatus, AcLine, AcOutputLine, AcOutputStatus, AcPhase, AcPower, AcVoltage,
    Acceptability, ConverterCondition, ConverterState, ConverterStatus, DcVoltageCurrent, Waveform,
};
pub use environment::{
    Environment, EnvironmentObsolete, Humidity, HumiditySource, Pressure, PressureSource,
    Temperature, TemperatureExtended, TemperatureSource,
};
pub use gnss::{
    GnssDops, GnssIntegrity, GnssMethod, GnssMode, GnssPosition, GnssType, ReferenceStation,
    SystemTime, TimeDate, TimeSource, UtcStamp,
};
pub use motion::{Acceleration, DelaySource, Heave, Leeway, SetAndDrift, VesselSpeedComponents};
pub use navigation::{
    AltitudeDelta, BearingAndDistance, ManOverboard, MarkType, MobPositionSource, MobStatus,
    PositionDelta, TimeToMark,
};
pub use network::{
    AddressClaim, CertificationLevel, ControllerState, DeviceClass, EquipmentStatus, Heartbeat,
    IndustryGroup, IsoAcknowledgement, IsoControl, IsoRequest, ProductInformation,
};
pub use power::{
    Battery, DcStatus, DcType, EngineCondition, EngineDynamic, EngineRapid, EngineStatus1,
    EngineStatus2, EngineWarning, FluidLevel, FluidType,
};
pub use route::{RouteDirection, RouteInformation, RouteWaypoint};
pub use satellites::{
    Datum, GnssSystem, RangeResidualMode, Satellite, SatelliteStatus, SatellitesInView,
};
pub use stations::{
    CurrentStation, FloodState, MeteorologicalStation, MooredBuoyStation, SalinityStation,
    TideStation, TideTendency,
};
pub use steering::{
    BearingMode, CrossTrackError, DataMode, DirectionData, DistanceLog, Gear, NavigationData,
    Rudder, RudderDirection, SmallCraftStatus, Transmission, TransmissionFlag, TransmissionStatus,
};
pub use switches::{BANK_SIZE, LoadController, SwitchAction, SwitchBankControl, SwitchBankStatus};
pub use texts::{AlertCategory, AlertText, AlertType, ConfigurationInformation, EngineStatic};
pub use trip::{EngineTripParameters, VesselTripParameters};
pub use windlass::{
    DockingStatus, RodeType, SpeedType, WindlassControl, WindlassControlEvent,
    WindlassControlEvents, WindlassDirection, WindlassMonitoringEvent, WindlassMonitoringEvents,
    WindlassMonitoringStatus, WindlassMotion, WindlassOperatingEvent, WindlassOperatingEvents,
    WindlassOperatingStatus,
};

/// What a course or heading is measured against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectionReference {
    /// True north.
    True,
    /// Magnetic north.
    Magnetic,
}

/// What a wind angle is measured against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindReference {
    /// True wind, direction from north.
    TrueNorth,
    /// True wind, direction from magnetic north.
    MagneticNorth,
    /// Apparent wind, from the bow.
    Apparent,
    /// True wind, from the bow, boat referenced.
    TrueBoat,
    /// True wind, from the bow, water referenced.
    TrueWater,
}

/// How the speed through water is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaterSpeedType {
    /// Paddle wheel.
    PaddleWheel,
    /// Pitot tube.
    PitotTube,
    /// Doppler.
    Doppler,
    /// Correlation (ultrasound).
    Correlation,
    /// Electromagnetic.
    ElectroMagnetic,
}

/// PGN 129025.
#[derive(Debug, Clone, PartialEq)]
pub struct PositionRapid {
    /// The position, when both coordinates are known and in range.
    pub position: Option<Position>,
}

/// PGN 129026.
#[derive(Debug, Clone, PartialEq)]
pub struct CogSog {
    /// What the course is measured against.
    pub reference: Option<DirectionReference>,
    /// Course over ground in [0, 2π).
    pub course: Option<Angle>,
    /// Speed over ground, m/s.
    pub speed: Option<f64>,
}

/// PGN 127250.
#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    /// The heading in [0, 2π).
    pub heading: Option<Angle>,
    /// Compass deviation within [-π, π].
    pub deviation: Option<Angle>,
    /// Magnetic variation within [-π, π].
    pub variation: Option<Angle>,
    /// What the heading is measured against.
    pub reference: Option<DirectionReference>,
}

/// PGN 127251.
#[derive(Debug, Clone, PartialEq)]
pub struct RateOfTurn {
    /// Rad/s, positive to starboard.
    pub rate: Option<f64>,
}

/// PGN 127257.
#[derive(Debug, Clone, PartialEq)]
pub struct Attitude {
    /// Yaw within [-π, π].
    pub yaw: Option<Angle>,
    /// Pitch within [-π, π].
    pub pitch: Option<Angle>,
    /// Roll within [-π, π].
    pub roll: Option<Angle>,
}

/// PGN 127258.
#[derive(Debug, Clone, PartialEq)]
pub struct MagneticVariation {
    /// The database's code of where the variation comes from.
    pub source: Option<u8>,
    /// The variation within [-π, π].
    pub variation: Option<Angle>,
}

/// PGN 128259.
#[derive(Debug, Clone, PartialEq)]
pub struct Speed {
    /// Speed through water, m/s.
    pub through_water: Option<f64>,
    /// Speed over ground, m/s.
    pub over_ground: Option<f64>,
    /// How the speed through water is measured.
    pub water_speed_type: Option<WaterSpeedType>,
}

/// PGN 128267.
#[derive(Debug, Clone, PartialEq)]
pub struct WaterDepth {
    /// Depth below the transducer, metres.
    pub depth: Option<f64>,
    /// Transducer offset, metres: positive to the waterline, negative to the keel.
    pub offset: Option<f64>,
    /// The greatest depth the transducer measures, metres.
    pub range: Option<f64>,
}

/// PGN 130306.
#[derive(Debug, Clone, PartialEq)]
pub struct Wind {
    /// Wind speed, m/s.
    pub speed: Option<f64>,
    /// The angle in [0, 2π); absent when its reference is.
    pub angle: Option<Angle>,
    /// What the angle is measured against.
    pub reference: Option<WindReference>,
}

/// A typed message.
#[derive(Debug, Clone, PartialEq)]
pub enum Typed {
    /// PGN 129025.
    PositionRapid(PositionRapid),
    /// PGN 129026.
    CogSog(CogSog),
    /// PGN 127250.
    Heading(Heading),
    /// PGN 127251.
    RateOfTurn(RateOfTurn),
    /// PGN 127257.
    Attitude(Attitude),
    /// PGN 127258.
    MagneticVariation(MagneticVariation),
    /// PGN 128259.
    Speed(Speed),
    /// PGN 128267.
    WaterDepth(WaterDepth),
    /// PGN 130306.
    Wind(Wind),
    /// PGN 130310.
    EnvironmentObsolete(EnvironmentObsolete),
    /// PGN 130311.
    Environment(Environment),
    /// PGN 130312.
    Temperature(Temperature),
    /// PGN 130313.
    Humidity(Humidity),
    /// PGN 130314.
    Pressure(Pressure),
    /// PGN 130316.
    TemperatureExtended(TemperatureExtended),
    /// PGN 127488.
    EngineRapid(EngineRapid),
    /// PGN 127489.
    EngineDynamic(EngineDynamic),
    /// PGN 127505.
    FluidLevel(FluidLevel),
    /// PGN 127506.
    DcStatus(DcStatus),
    /// PGN 127508.
    Battery(Battery),
    /// PGN 126992.
    SystemTime(SystemTime),
    /// PGN 129033.
    TimeDate(TimeDate),
    /// PGN 129029.
    GnssPosition(GnssPosition),
    /// PGN 129539.
    GnssDops(GnssDops),
    /// PGN 127245.
    Rudder(Rudder),
    /// PGN 127493.
    Transmission(Transmission),
    /// PGN 128275.
    DistanceLog(DistanceLog),
    /// PGN 129283.
    CrossTrackError(CrossTrackError),
    /// PGN 129284.
    NavigationData(NavigationData),
    /// PGN 130576.
    SmallCraftStatus(SmallCraftStatus),
    /// PGN 130577.
    DirectionData(DirectionData),
    /// PGN 129540.
    SatellitesInView(SatellitesInView),
    /// PGN 129044.
    Datum(Datum),
    /// PGN 59904.
    IsoRequest(IsoRequest),
    /// PGN 59392.
    IsoAcknowledgement(IsoAcknowledgement),
    /// PGN 60928.
    AddressClaim(AddressClaim),
    /// PGN 126993.
    Heartbeat(Heartbeat),
    /// PGN 126996.
    ProductInformation(ProductInformation),
    /// PGN 127237.
    HeadingTrackControl(HeadingTrackControl),
    /// PGN 126998.
    ConfigurationInformation(ConfigurationInformation),
    /// PGN 127498.
    EngineStatic(EngineStatic),
    /// PGN 126985.
    AlertText(AlertText),
    /// PGN 129285.
    RouteInformation(RouteInformation),
    /// PGN 129038.
    AisClassAPosition(AisClassAPosition),
    /// PGN 129039.
    AisClassBPosition(AisClassBPosition),
    /// PGN 129040.
    AisClassBExtended(AisClassBExtended),
    /// PGN 129041.
    AisAtonReport(AisAtonReport),
    /// PGN 129793.
    AisUtcReport(AisUtcReport),
    /// PGN 129794.
    AisClassAStatic(AisClassAStatic),
    /// PGN 129809.
    AisClassBStaticA(AisClassBStaticA),
    /// PGN 129810.
    AisClassBStaticB(AisClassBStaticB),
    /// PGNs 129795 and 129797.
    AisBinary(AisBinary),
    /// PGN 129798.
    AisSarPosition(AisSarPosition),
    /// PGN 129801.
    AisAddressedSafety(AisAddressedSafety),
    /// PGN 129802.
    AisSafetyBroadcast(AisSafetyBroadcast),
    /// PGN 129813.
    AisLongRange(AisLongRange),
    /// PGN 128000.
    Leeway(Leeway),
    /// PGN 127252.
    Heave(Heave),
    /// PGN 129291.
    SetAndDrift(SetAndDrift),
    /// PGN 130578.
    VesselSpeedComponents(VesselSpeedComponents),
    /// PGN 128001.
    Acceleration(Acceleration),
    /// PGN 127233.
    ManOverboard(ManOverboard),
    /// PGN 129301.
    TimeToMark(TimeToMark),
    /// PGN 129302.
    BearingAndDistance(BearingAndDistance),
    /// PGN 129027.
    PositionDelta(PositionDelta),
    /// PGN 129028.
    AltitudeDelta(AltitudeDelta),
    /// PGN 126983.
    Alert(Alert),
    /// PGN 126984.
    AlertResponse(AlertResponse),
    /// PGN 126986.
    AlertConfiguration(AlertConfiguration),
    /// PGN 126987.
    AlertThreshold(AlertThreshold),
    /// PGN 126988.
    AlertValue(AlertValue),
    /// PGN 127503.
    AcInputStatus(AcInputStatus),
    /// PGN 127504.
    AcOutputStatus(AcOutputStatus),
    /// PGN 127744, 127745 and 127746.
    AcPower(AcPower),
    /// PGN 127747, 127748 and 127749.
    AcVoltage(AcVoltage),
    /// PGN 127750.
    ConverterStatus(ConverterStatus),
    /// PGN 127751.
    DcVoltageCurrent(DcVoltageCurrent),
    /// PGN 127507.
    ChargerStatus(ChargerStatus),
    /// PGN 127509.
    InverterStatus(InverterStatus),
    /// PGN 127510.
    ChargerConfiguration(ChargerConfiguration),
    /// PGN 127511.
    InverterConfiguration(InverterConfiguration),
    /// PGN 127512.
    AgsConfiguration(AgsConfiguration),
    /// PGN 127513.
    BatteryConfiguration(BatteryConfiguration),
    /// PGN 127514.
    AgsStatus(AgsStatus),
    /// PGN 127500.
    LoadController(LoadController),
    /// PGN 127501.
    SwitchBankStatus(SwitchBankStatus),
    /// PGN 127502.
    SwitchBankControl(SwitchBankControl),
    /// PGN 130320.
    TideStation(TideStation),
    /// PGN 130321.
    SalinityStation(SalinityStation),
    /// PGN 130322.
    CurrentStation(CurrentStation),
    /// PGN 130323.
    MeteorologicalStation(MeteorologicalStation),
    /// PGN 130324.
    MooredBuoyStation(MooredBuoyStation),
    /// PGN 128776.
    WindlassControl(WindlassControl),
    /// PGN 128777.
    WindlassOperatingStatus(WindlassOperatingStatus),
    /// PGN 128778.
    WindlassMonitoringStatus(WindlassMonitoringStatus),
    /// PGN 127490.
    ElectricDriveStatus(ElectricDriveStatus),
    /// PGN 127491.
    EnergyStorageStatus(EnergyStorageStatus),
    /// PGN 127494.
    ElectricDriveInformation(ElectricDriveInformation),
    /// PGN 127495.
    EnergyStorageInformation(EnergyStorageInformation),
    /// PGN 127496.
    VesselTripParameters(VesselTripParameters),
    /// PGN 127497.
    EngineTripParameters(EngineTripParameters),
    /// A definition with a message generated from the database (SPEC-0128).
    Message(messages::Message),
    /// PGNs 65001 to 65030: volts, hertz and amperes.
    AcBasicQuantities(AcBasicQuantities),
    /// PGNs 65001 to 65030: watts and volt-amperes.
    AcRealPower(AcRealPower),
    /// PGNs 65001 to 65030: reactive power.
    AcReactivePower(AcReactivePower),
    /// PGNs 65005 and 65018.
    AcEnergy(AcEnergy),
}

/// Whether an AIS message says that the own transponder sends it, as VDO does in NMEA 0183.
pub fn ais_transmitted(pgn: u32, payload: &[u8]) -> bool {
    match pgn {
        129795 | 129797 => ais::is_own(ais_binary::transceiver(payload)),
        _ => decode(pgn, payload).is_some_and(|d| ais::transmitted(&d)),
    }
}

/// Decodes a payload of one of the PGNs of SPEC-0028, SPEC-0035, SPEC-0036, SPEC-0037, SPEC-0038, SPEC-0039, SPEC-0040, SPEC-0041, SPEC-0043, SPEC-0044, SPEC-0045, SPEC-0046, SPEC-0047, SPEC-0048, SPEC-0049, SPEC-0050, SPEC-0052, SPEC-0054, SPEC-0055, SPEC-0056, SPEC-0059, SPEC-0062, SPEC-0080 and SPEC-0088 into typed values.
pub fn typed(pgn: u32, payload: &[u8]) -> Option<Typed> {
    // These two have a field of variable length, which `decode` does not read.
    match pgn {
        129795 => return Some(Typed::AisBinary(ais_binary::addressed(payload))),
        129797 => return Some(Typed::AisBinary(ais_binary::broadcast(payload))),
        _ => {}
    }
    let d = match pgn {
        129025
        | 129026
        | 127250
        | 127251
        | 127257
        | 127258
        | 128259
        | 128267
        | 130306
        | 130310
        | 130311
        | 130312
        | 130313
        | 130314
        | 130316
        | 127488
        | 127489
        | 127505
        | 127506
        | 127508
        | 126992
        | 129033
        | 129029
        | 129539
        | 127245
        | 127493
        | 128275
        | 129283
        | 129284
        | 130576
        | 130577
        | 129540
        | 129044
        | 59904
        | 59392
        | 60928
        | 126993
        | 126996
        | 127237
        | 126998
        | 127498
        | 126985
        | 129285
        | 129038
        | 129039
        | 129040
        | 129041
        | 129793
        | 129794
        | 129809
        | 129810
        | 129798
        | 129801
        | 129802
        | 129813
        | 128000
        | 128001
        | 127252
        | 129291
        | 130578
        | 127233
        | 129301
        | 129302
        | 129027
        | 129028
        | 126983
        | 126984
        | 126986
        | 126987
        | 126988
        | 127503
        | 127504
        | 127744
        | 127745
        | 127746
        | 127747
        | 127748
        | 127749
        | 127750
        | 127751
        | 127507
        | 127509
        | 127510
        | 127511
        | 127512
        | 127513
        | 127514
        | 127500
        | 127501
        | 127502
        | 127490
        | 127491
        | 127494
        | 127495
        | 127496
        | 127497
        | 128776
        | 128777
        | 128778
        | 130320
        | 130321
        | 130322
        | 130323
        | 130324
        | 65001..=65030 => decode(pgn, payload)?,
        _ => {
            let mut decoded = decode(pgn, payload)?;
            crate::n2k::rules::apply(&mut decoded);
            let message = messages::from_decoded(&decoded)?;
            return Some(Typed::Message(message));
        }
    };
    Some(match pgn {
        129025 => Typed::PositionRapid(position_rapid(&d)),
        129026 => Typed::CogSog(cog_sog(&d)),
        127250 => Typed::Heading(heading(&d)),
        127251 => Typed::RateOfTurn(RateOfTurn {
            rate: number(&d, "rate"),
        }),
        127257 => Typed::Attitude(attitude(&d)),
        127258 => Typed::MagneticVariation(MagneticVariation {
            source: code(&d, "source").and_then(|c| u8::try_from(c).ok()),
            variation: signed_angle(number(&d, "variation")),
        }),
        128259 => Typed::Speed(speed(&d)),
        128267 => Typed::WaterDepth(WaterDepth {
            depth: number(&d, "depth"),
            offset: number(&d, "offset"),
            range: number(&d, "range"),
        }),
        130310 => Typed::EnvironmentObsolete(environment::environment_obsolete(&d)),
        130311 => Typed::Environment(environment::environment(&d)),
        130312 => Typed::Temperature(environment::temperature(&d)),
        130313 => Typed::Humidity(environment::humidity(&d)),
        130314 => Typed::Pressure(environment::pressure(&d)),
        130316 => Typed::TemperatureExtended(environment::temperature_extended(&d)),
        127488 => Typed::EngineRapid(power::engine_rapid(&d)),
        127489 => Typed::EngineDynamic(power::engine_dynamic(&d)),
        127505 => Typed::FluidLevel(power::fluid_level(&d)),
        127506 => Typed::DcStatus(power::dc_status(&d)),
        127508 => Typed::Battery(power::battery(&d)),
        126992 => Typed::SystemTime(gnss::system_time(&d)),
        129033 => Typed::TimeDate(gnss::time_date(&d)),
        129029 => Typed::GnssPosition(gnss::gnss_position(&d)),
        129539 => Typed::GnssDops(gnss::gnss_dops(&d)),
        127245 => Typed::Rudder(steering::rudder(&d)),
        127493 => Typed::Transmission(steering::transmission(&d)),
        128275 => Typed::DistanceLog(steering::distance_log(&d)),
        129283 => Typed::CrossTrackError(steering::cross_track_error(&d)),
        129284 => Typed::NavigationData(steering::navigation_data(&d)),
        130576 => Typed::SmallCraftStatus(steering::small_craft_status(&d)),
        130577 => Typed::DirectionData(steering::direction_data(&d)),
        129540 => Typed::SatellitesInView(satellites::satellites_in_view(&d)),
        129044 => Typed::Datum(satellites::datum(&d)),
        59904 => Typed::IsoRequest(network::iso_request(&d)),
        59392 => Typed::IsoAcknowledgement(network::iso_acknowledgement(&d)),
        60928 => Typed::AddressClaim(network::address_claim(&d, payload)),
        126993 => Typed::Heartbeat(network::heartbeat(&d)),
        126996 => Typed::ProductInformation(network::product_information(&d)),
        127237 => Typed::HeadingTrackControl(control::heading_track_control(&d)),
        126998 => Typed::ConfigurationInformation(texts::configuration_information(&d)),
        127498 => Typed::EngineStatic(texts::engine_static(&d)),
        126985 => Typed::AlertText(texts::alert_text(&d)),
        129285 => Typed::RouteInformation(route::route_information(&d)),
        129038 => Typed::AisClassAPosition(ais::class_a(&d)),
        129039 => Typed::AisClassBPosition(ais::class_b(&d)),
        129040 => Typed::AisClassBExtended(ais_extra::class_b_extended(&d)),
        129041 => Typed::AisAtonReport(ais_extra::aton_report(&d)),
        129793 => Typed::AisUtcReport(ais_static::utc_report(&d)),
        129794 => Typed::AisClassAStatic(ais_static::class_a_static(&d)),
        129809 => Typed::AisClassBStaticA(ais_static::class_b_static_a(&d)),
        129810 => Typed::AisClassBStaticB(ais_static::class_b_static_b(&d)),
        129798 => Typed::AisSarPosition(ais_other::sar(&d)),
        129801 => Typed::AisAddressedSafety(ais_other::addressed_safety(&d)),
        129802 => Typed::AisSafetyBroadcast(ais_other::safety_broadcast(&d)),
        129813 => Typed::AisLongRange(ais_other::long_range(&d)),
        128000 => Typed::Leeway(motion::leeway(&d)),
        128001 => Typed::Acceleration(motion::acceleration(&d)),
        127252 => Typed::Heave(motion::heave(&d)),
        129291 => Typed::SetAndDrift(motion::set_and_drift(&d)),
        130578 => Typed::VesselSpeedComponents(motion::vessel_speed_components(&d)),
        127233 => Typed::ManOverboard(navigation::man_overboard(&d)),
        129301 => Typed::TimeToMark(navigation::time_to_mark(&d)),
        129302 => Typed::BearingAndDistance(navigation::bearing_and_distance(&d)),
        129027 => Typed::PositionDelta(navigation::position_delta(&d)),
        129028 => Typed::AltitudeDelta(navigation::altitude_delta(&d)),
        126983 => Typed::Alert(alerts::alert(&d)),
        126984 => Typed::AlertResponse(alerts::alert_response(&d)),
        126986 => Typed::AlertConfiguration(alerts::alert_configuration(&d)),
        126987 => Typed::AlertThreshold(alerts::alert_threshold(&d)),
        126988 => Typed::AlertValue(alerts::alert_value(&d)),
        127503 => Typed::AcInputStatus(electrical::ac_input(&d)),
        127504 => Typed::AcOutputStatus(electrical::ac_output(&d)),
        127744 => Typed::AcPower(electrical::ac_power(&d, AcPhase::A)),
        127745 => Typed::AcPower(electrical::ac_power(&d, AcPhase::B)),
        127746 => Typed::AcPower(electrical::ac_power(&d, AcPhase::C)),
        127747 => Typed::AcVoltage(electrical::ac_voltage(&d, AcPhase::A)),
        127748 => Typed::AcVoltage(electrical::ac_voltage(&d, AcPhase::B)),
        127749 => Typed::AcVoltage(electrical::ac_voltage(&d, AcPhase::C)),
        127750 => Typed::ConverterStatus(electrical::converter_status(&d)),
        127751 => Typed::DcVoltageCurrent(electrical::dc_voltage_current(&d)),
        127507 => Typed::ChargerStatus(chargers::charger_status(&d)),
        127509 => Typed::InverterStatus(chargers::inverter_status(&d)),
        127510 => Typed::ChargerConfiguration(chargers::charger_configuration(&d)),
        127511 => Typed::InverterConfiguration(chargers::inverter_configuration(&d)),
        127512 => Typed::AgsConfiguration(chargers::ags_configuration(&d)),
        127513 => Typed::BatteryConfiguration(chargers::battery_configuration(&d)),
        127514 => Typed::AgsStatus(chargers::ags_status(&d)),
        127500 => Typed::LoadController(switches::load_controller(&d)),
        127501 => Typed::SwitchBankStatus(switches::switch_bank_status(&d)),
        127502 => Typed::SwitchBankControl(switches::switch_bank_control(&d)),
        130320 => Typed::TideStation(stations::tide(&d)),
        130321 => Typed::SalinityStation(stations::salinity(&d)),
        130322 => Typed::CurrentStation(stations::current(&d)),
        130323 => Typed::MeteorologicalStation(stations::meteorological(&d)),
        130324 => Typed::MooredBuoyStation(stations::moored_buoy(&d)),
        128776 => Typed::WindlassControl(windlass::windlass_control(&d)),
        128777 => Typed::WindlassOperatingStatus(windlass::windlass_operating(&d)),
        128778 => Typed::WindlassMonitoringStatus(windlass::windlass_monitoring(&d)),
        127490 => Typed::ElectricDriveStatus(drive::electric_drive_status(&d)),
        127491 => Typed::EnergyStorageStatus(drive::energy_storage_status(&d)),
        127494 => Typed::ElectricDriveInformation(drive::electric_drive_information(&d)),
        127495 => Typed::EnergyStorageInformation(drive::energy_storage_information(&d)),
        127496 => Typed::VesselTripParameters(trip::vessel_trip_parameters(&d)),
        127497 => Typed::EngineTripParameters(trip::engine_trip_parameters(&d)),
        65001 | 65002 | 65003 | 65004 | 65008 | 65011 | 65014 | 65017 | 65021 | 65024 | 65027
        | 65030 => Typed::AcBasicQuantities(ac_quantities::basic(&d, pgn)),
        65007 | 65010 | 65013 | 65016 | 65020 | 65023 | 65026 | 65029 => {
            Typed::AcRealPower(ac_quantities::real_power(&d, pgn))
        }
        65006 | 65009 | 65012 | 65015 | 65019 | 65022 | 65025 | 65028 => {
            Typed::AcReactivePower(ac_quantities::reactive_power(&d, pgn))
        }
        65005 | 65018 => Typed::AcEnergy(ac_quantities::energy(&d, pgn)),
        _ => Typed::Wind(wind(&d)),
    })
}

/// What the rounding of a conversion from degrees may add to an angle at its limit, radians.
const RANGE_SLACK: f64 = 1.0 / 1_099_511_627_776.0; // 2^-40, about 9e-13: exact in a sum with π or π/2

/// A field's quantity, when the message has one (not unknown, out of range or reserved).
fn number(d: &Decoded<'_>, id: &str) -> Option<f64> {
    match d.fields.iter().find(|f| f.info.id == id)?.value {
        Value::Number(n) => Some(n),
        _ => None,
    }
}

/// A field's code, when the message has one.
fn code(d: &Decoded<'_>, id: &str) -> Option<u64> {
    match d.fields.iter().find(|f| f.info.id == id)?.value {
        Value::Code(c) => Some(c),
        _ => None,
    }
}

/// An angle of a full turn at most, from 0 up to but not including 2π (Decision 2).
fn unsigned_angle(radians: Option<f64>) -> Option<Angle> {
    radians
        .filter(|r| (0.0..2.0 * PI).contains(r))
        .map(Angle::from_radians)
}

/// An angle within half a turn either way (Decision 2).
fn signed_angle(radians: Option<f64>) -> Option<Angle> {
    radians
        .filter(|r| (-PI..=PI).contains(r))
        .map(Angle::from_radians)
}

/// The direction reference of a course or heading; `Err` when the sender says the value is in error.
fn direction_reference(raw: Option<u64>) -> Result<Option<DirectionReference>, ()> {
    match raw {
        Some(0) => Ok(Some(DirectionReference::True)),
        Some(1) => Ok(Some(DirectionReference::Magnetic)),
        Some(2) => Err(()),
        _ => Ok(None),
    }
}

fn position_rapid(d: &Decoded<'_>) -> PositionRapid {
    let position = match (number(d, "latitude"), number(d, "longitude")) {
        (Some(lat), Some(lon)) => position_in_range(lat, lon),
        _ => None,
    };
    PositionRapid { position }
}

/// A position from radians. `Position` wraps a longitude beyond a half turn; a sender that sends one
/// is wrong, so it is refused here. The slack is far below one step of the raw value (1e-7 degrees).
fn position_in_range(latitude: f64, longitude: f64) -> Option<Position> {
    if latitude.abs() > PI / 2.0 + RANGE_SLACK || longitude.abs() > PI + RANGE_SLACK {
        return None;
    }
    Position::from_radians(
        latitude.clamp(-PI / 2.0, PI / 2.0),
        longitude.clamp(-PI, PI),
    )
    .ok()
}

fn cog_sog(d: &Decoded<'_>) -> CogSog {
    let speed = number(d, "sog");
    match direction_reference(code(d, "cogReference")) {
        Ok(reference) => CogSog {
            reference,
            course: unsigned_angle(number(d, "cog")),
            speed,
        },
        Err(()) => CogSog {
            reference: None,
            course: None,
            speed,
        },
    }
}

fn heading(d: &Decoded<'_>) -> Heading {
    match direction_reference(code(d, "reference")) {
        Ok(reference) => Heading {
            heading: unsigned_angle(number(d, "heading")),
            deviation: signed_angle(number(d, "deviation")),
            variation: signed_angle(number(d, "variation")),
            reference,
        },
        Err(()) => Heading {
            heading: None,
            deviation: None,
            variation: None,
            reference: None,
        },
    }
}

fn attitude(d: &Decoded<'_>) -> Attitude {
    Attitude {
        yaw: signed_angle(number(d, "yaw")),
        pitch: signed_angle(number(d, "pitch")),
        roll: signed_angle(number(d, "roll")),
    }
}

fn speed(d: &Decoded<'_>) -> Speed {
    let water_speed_type = match code(d, "speedWaterReferencedType") {
        Some(0) => Some(WaterSpeedType::PaddleWheel),
        Some(1) => Some(WaterSpeedType::PitotTube),
        Some(2) => Some(WaterSpeedType::Doppler),
        Some(3) => Some(WaterSpeedType::Correlation),
        Some(4) => Some(WaterSpeedType::ElectroMagnetic),
        _ => None,
    };
    Speed {
        through_water: number(d, "speedWaterReferenced"),
        over_ground: number(d, "speedGroundReferenced"),
        water_speed_type,
    }
}

fn wind(d: &Decoded<'_>) -> Wind {
    let reference = match code(d, "reference") {
        Some(0) => Some(WindReference::TrueNorth),
        Some(1) => Some(WindReference::MagneticNorth),
        Some(2) => Some(WindReference::Apparent),
        Some(3) => Some(WindReference::TrueBoat),
        Some(4) => Some(WindReference::TrueWater),
        _ => None,
    };
    let angle = reference.and_then(|_| unsigned_angle(number(d, "windAngle")));
    Wind {
        speed: number(d, "windSpeed"),
        angle,
        reference,
    }
}

#[cfg(test)]
mod tests;
