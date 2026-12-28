//! SPEC-0028 criterion 15 and SPEC-0035 criterion 13 and SPEC-0036 criterion 12 and SPEC-0037 criterion 11 and SPEC-0038 criterion 10 and SPEC-0039 criterion 7 and SPEC-0040 criterion 9 and SPEC-0045 criterion 6 and SPEC-0046 criterion 6 and SPEC-0047 criterion 8 and SPEC-0048 criterion 8 and SPEC-0049 criterion 9 and SPEC-0056 criterion 6 and SPEC-0059 criterion 5 and SPEC-0062 criterion 6 and SPEC-0080 criterion 7 and SPEC-0088 criterion 7: the typed decoders never panic, and every angle and number they return is
//! finite and in its range. Run with `cargo +nightly fuzz run n2k_typed` from `crates/ingest`
//! (see ADR-0023).
//!
//! The first byte picks one of the PGNs of the table, or an arbitrary number from the next two bytes; the rest is
//! the payload.

#![no_main]

use core::f64::consts::PI;

use ingest::n2k::typed::{typed, Typed};
use libfuzzer_sys::fuzz_target;

const PGNS: [u32; 132] = [
    129025, 129026, 127250, 127251, 127257, 127258, 128259, 128267, 130306, 130310, 130311, 130312,
    130313, 130314, 130316, 127488, 127489, 127505, 127506, 127508,
    126992, 129033, 129029, 129539, 127245, 127493, 128275, 129283, 129284, 130577,
    129540, 129044, 59904, 59392, 60928, 126993, 126996, 127237,
    129038, 129039, 129040, 129041, 129793, 129794, 129809, 129810, 128000, 128001, 127252, 129291, 130578, 127233, 129301, 129302, 129027, 129028, 126983, 126984, 126986, 126987, 126988, 127503, 127504, 127744, 127745, 127746, 127747, 127748, 127749,
    127750, 127751, 127507, 127509, 127510, 127511, 127512, 127513, 127514,
    127500, 127501, 127502,
    127490, 127491, 127494, 127495, 127496, 127497,
    128776, 128777, 128778,
    130320, 130321, 130322, 130323, 130324,
    129798, 129801, 129802, 129813, 129795, 129797,
    65001, 65002, 65003, 65004, 65005, 65006, 65007, 65008, 65009, 65010, 65011, 65012, 65013, 65014, 65015, 65016, 65017, 65018, 65019, 65020, 65021, 65022, 65023, 65024, 65025, 65026, 65027, 65028, 65029, 65030,
    130822,
];

fuzz_target!(|data: &[u8]| {
    let [pick, a, b, payload @ ..] = data else {
        return;
    };
    let pgn = match PGNS.get(usize::from(*pick)) {
        Some(pgn) => *pgn,
        None => u32::from(*a) | (u32::from(*b) << 8),
    };
    let Some(value) = typed(pgn, payload) else {
        return;
    };
    let check = |radians: Option<f64>, low: f64, high: f64| {
        if let Some(r) = radians {
            assert!(r.is_finite() && r >= low && r <= high);
        }
    };
    let finite = |n: Option<f64>| assert!(n.is_none_or(f64::is_finite));
    let utc = |u: ingest::n2k::typed::UtcStamp| {
        check(u.seconds, 0.0, 86_401.0);
        if let Some(s) = u.seconds {
            assert!(s < 86_401.0);
        }
        finite(u.unix_seconds());
    };
    match value {
        Typed::Message(_) => {}
        Typed::AcBasicQuantities(v) => {
            for n in [v.line_to_line, v.line_to_neutral, v.frequency, v.current] {
                finite(n);
            }
        }
        Typed::AcRealPower(v) => {
            finite(v.real_power);
            finite(v.apparent_power);
        }
        Typed::AcReactivePower(v) => {
            finite(v.reactive_power);
            check(v.power_factor, -1.0, 1.0);
        }
        Typed::AcEnergy(v) => {
            finite(v.exported);
            finite(v.imported);
        }
        Typed::PositionRapid(v) => {
            if let Some(p) = v.position {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
        }
        Typed::CogSog(v) => {
            check(v.course.map(|a| a.radians()), 0.0, 2.0 * PI);
            finite(v.speed);
        }
        Typed::Heading(v) => {
            check(v.heading.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.deviation.map(|a| a.radians()), -PI, PI);
            check(v.variation.map(|a| a.radians()), -PI, PI);
        }
        Typed::RateOfTurn(v) => finite(v.rate),
        Typed::Attitude(v) => {
            check(v.yaw.map(|a| a.radians()), -PI, PI);
            check(v.pitch.map(|a| a.radians()), -PI, PI);
            check(v.roll.map(|a| a.radians()), -PI, PI);
        }
        Typed::MagneticVariation(v) => check(v.variation.map(|a| a.radians()), -PI, PI),
        Typed::Speed(v) => {
            finite(v.through_water);
            finite(v.over_ground);
        }
        Typed::WaterDepth(v) => {
            finite(v.depth);
            finite(v.offset);
            finite(v.range);
        }
        Typed::Wind(v) => {
            finite(v.speed);
            check(v.angle.map(|a| a.radians()), 0.0, 2.0 * PI);
        }
        Typed::EnvironmentObsolete(v) => {
            finite(v.water_temperature);
            finite(v.air_temperature);
            finite(v.pressure);
        }
        Typed::Environment(v) => {
            finite(v.temperature);
            finite(v.pressure);
            check(v.humidity, 0.0, 1.0);
        }
        Typed::Temperature(v) => {
            finite(v.actual);
            finite(v.set);
        }
        Typed::Humidity(v) => {
            check(v.actual, 0.0, 1.0);
            check(v.set, 0.0, 1.0);
        }
        Typed::Pressure(v) => finite(v.pressure),
        Typed::TemperatureExtended(v) => {
            finite(v.temperature);
            finite(v.set);
        }
        Typed::EngineRapid(v) => {
            finite(v.speed);
            finite(v.boost_pressure);
            check(v.tilt_trim, -1.0, 1.0);
        }
        Typed::EngineDynamic(v) => {
            for n in [
                v.oil_pressure,
                v.oil_temperature,
                v.temperature,
                v.alternator_potential,
                v.fuel_rate,
                v.total_hours,
                v.coolant_pressure,
                v.fuel_pressure,
            ] {
                finite(n);
            }
            check(v.load, 0.0, 1.0);
            check(v.torque, -1.0, 1.0);
        }
        Typed::FluidLevel(v) => {
            check(v.level, 0.0, 1.0);
            finite(v.capacity);
        }
        Typed::DcStatus(v) => {
            check(v.state_of_charge, 0.0, 1.0);
            check(v.state_of_health, 0.0, 1.0);
            finite(v.time_remaining);
            finite(v.ripple_voltage);
            finite(v.remaining_capacity);
        }
        Typed::Battery(v) => {
            finite(v.voltage);
            finite(v.current);
            finite(v.temperature);
        }
        Typed::SystemTime(v) => utc(v.utc),
        Typed::TimeDate(v) => {
            utc(v.utc);
            check(v.local_offset, -86_400.0, 86_400.0);
        }
        Typed::GnssPosition(v) => {
            utc(v.utc);
            if let Some(p) = v.position {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
            check(v.altitude, -100_000.0, 100_000.0);
            finite(v.geoidal_separation);
            check(v.hdop, 0.0, f64::MAX);
            check(v.pdop, 0.0, f64::MAX);
            for station in &v.reference_stations {
                finite(station.age_of_correction);
            }
            assert!(v.reference_stations.len() <= 255);
        }
        Typed::Rudder(v) => {
            check(v.angle_order.map(|a| a.radians()), -PI, PI);
            check(v.position.map(|a| a.radians()), -PI, PI);
        }
        Typed::Transmission(v) => {
            finite(v.oil_pressure);
            finite(v.oil_temperature);
        }
        Typed::DistanceLog(v) => {
            utc(v.utc);
            finite(v.total);
            finite(v.trip);
        }
        Typed::CrossTrackError(v) => finite(v.xte),
        Typed::NavigationData(v) => {
            utc(v.eta);
            finite(v.distance_to_waypoint);
            finite(v.closing_velocity);
            check(v.bearing_origin_to_destination.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.bearing_position_to_destination.map(|a| a.radians()), 0.0, 2.0 * PI);
            if let Some(p) = v.destination {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
        }
        Typed::SmallCraftStatus(v) => {
            check(v.port_trim_tab, -1.28, 1.27);
            check(v.starboard_trim_tab, -1.28, 1.27);
        }
        Typed::DirectionData(v) => {
            finite(v.sog);
            finite(v.speed_through_water);
            finite(v.drift);
            check(v.cog.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.heading.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.set.map(|a| a.radians()), 0.0, 2.0 * PI);
        }
        Typed::SatellitesInView(v) => {
            assert!(v.satellites.len() <= 255);
            for s in &v.satellites {
                check(s.elevation.map(|a| a.radians()), -PI / 2.0, PI / 2.0);
                check(s.azimuth.map(|a| a.radians()), 0.0, 2.0 * PI);
                finite(s.snr);
                finite(s.range_residual);
            }
        }
        Typed::Datum(v) => {
            check(v.delta_latitude.map(|a| a.radians()), -PI / 2.0, PI / 2.0);
            check(v.delta_longitude.map(|a| a.radians()), -PI, PI);
            finite(v.delta_altitude);
        }
        Typed::IsoRequest(v) => assert!(v.pgn.is_none_or(|p| p < 262_144)),
        Typed::IsoAcknowledgement(v) => assert!(v.pgn.is_none_or(|p| p < 262_144)),
        Typed::AddressClaim(_) => {}
        Typed::Heartbeat(v) => finite(v.data_transmit_offset),
        Typed::ProductInformation(v) => finite(v.nmea2000_version),
        Typed::ConfigurationInformation(v) => {
            for text in [
                &v.installation_description1,
                &v.installation_description2,
                &v.manufacturer_information,
            ] {
                assert!(text.as_ref().is_none_or(|t| !t.is_empty()));
            }
        }
        Typed::EngineStatic(v) => {
            check(v.rated_speed, 0.0, f64::MAX);
            for text in [&v.vin, &v.software_id] {
                assert!(text.as_ref().is_none_or(|t| !t.is_empty()));
            }
        }
        Typed::RouteInformation(v) => {
            assert!(v.name.as_ref().is_none_or(|t| !t.is_empty()));
            assert!(v.waypoints.len() <= 255);
            for w in &v.waypoints {
                assert!(w.name.as_ref().is_none_or(|t| !t.is_empty()));
                if let Some(p) = w.position {
                    assert!(
                        p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0
                    );
                }
            }
        }
        Typed::AisClassAPosition(v) => {
            if let Some(p) = v.position {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
            check(v.course.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.heading.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.speed, 0.0, f64::MAX);
            finite(v.rate_of_turn);
        }
        Typed::AisClassBPosition(v) => {
            if let Some(p) = v.position {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
            check(v.course.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.heading.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.speed, 0.0, f64::MAX);
        }
        Typed::AisClassBExtended(v) => {
            if let Some(p) = v.position {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
            check(v.course.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.heading.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.speed, 0.0, f64::MAX);
            for n in [
                v.dimensions.length,
                v.dimensions.beam,
                v.dimensions.from_starboard,
                v.dimensions.from_bow,
            ] {
                check(n, 0.0, f64::MAX);
            }
            assert!(v.name.as_ref().is_none_or(|t| !t.is_empty()));
        }
        Typed::AisAtonReport(v) => {
            if let Some(p) = v.position {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
            for n in [v.length, v.beam, v.from_starboard_edge, v.from_north_edge] {
                check(n, 0.0, f64::MAX);
            }
            assert!(v.aton_type.is_none_or(|t| t <= 31));
            assert!(v.name.as_ref().is_none_or(|t| !t.is_empty()));
        }
        Typed::AisUtcReport(v) => {
            if let Some(p) = v.position {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
            utc(v.time);
        }
        Typed::AisClassAStatic(v) => {
            for n in [
                v.dimensions.length,
                v.dimensions.beam,
                v.dimensions.from_starboard,
                v.dimensions.from_bow,
                v.draft,
            ] {
                check(n, 0.0, f64::MAX);
            }
            utc(v.eta);
            for text in [&v.call_sign, &v.name, &v.destination] {
                assert!(text.as_ref().is_none_or(|t| !t.is_empty()));
            }
            assert!(v.ais_version.is_none_or(|n| n <= 3));
        }
        Typed::AisBinary(v) => {
            if let Some(a) = &v.application {
                assert!(a.data.len() <= payload.len() * 8);
            }
            let _ = v.content();
        }
        Typed::AisSarPosition(v) => {
            if let Some(p) = v.position {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
            check(v.course.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.speed, 0.0, f64::MAX);
            finite(v.altitude);
        }
        Typed::AisAddressedSafety(v) => {
            assert!(v.text.as_ref().is_none_or(|t| !t.is_empty()));
        }
        Typed::AisSafetyBroadcast(v) => {
            assert!(v.text.as_ref().is_none_or(|t| !t.is_empty()));
        }
        Typed::AisLongRange(v) => {
            if let Some(p) = v.position {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
            check(v.course.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.speed, 0.0, f64::MAX);
        }
        Typed::AisClassBStaticA(v) => {
            assert!(v.name.as_ref().is_none_or(|t| !t.is_empty()));
        }
        Typed::AisClassBStaticB(v) => {
            for n in [
                v.dimensions.length,
                v.dimensions.beam,
                v.dimensions.from_starboard,
                v.dimensions.from_bow,
            ] {
                check(n, 0.0, f64::MAX);
            }
            for text in [&v.vendor_id, &v.call_sign] {
                assert!(text.as_ref().is_none_or(|t| !t.is_empty()));
            }
        }
        Typed::Leeway(v) => {
            check(v.leeway.map(|a| a.radians()), -PI, PI);
        }
        Typed::Acceleration(v) => {
            for n in [v.longitudinal, v.transverse, v.vertical] {
                finite(n);
            }
        }
        Typed::Heave(v) => {
            finite(v.heave);
            check(v.delay, 0.0, f64::MAX);
        }
        Typed::SetAndDrift(v) => {
            check(v.set.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.drift, 0.0, f64::MAX);
        }
        Typed::VesselSpeedComponents(v) => {
            for n in [
                v.water_longitudinal,
                v.water_transverse,
                v.ground_longitudinal,
                v.ground_transverse,
                v.stern_water,
                v.stern_ground,
            ] {
                finite(n);
            }
        }
        Typed::ManOverboard(v) => {
            if let Some(p) = v.position {
                assert!(p.latitude_degrees().abs() <= 90.0 && p.longitude_degrees().abs() <= 180.0);
            }
            check(v.course.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.speed, 0.0, f64::MAX);
            check(v.activation_time, 0.0, 86_401.0);
            utc(v.position_time);
        }
        Typed::TimeToMark(v) => finite(v.time_to_mark),
        Typed::BearingAndDistance(v) => {
            check(v.bearing.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.distance, 0.0, f64::MAX);
        }
        Typed::PositionDelta(v) => {
            check(v.time_delta, 0.0, f64::MAX);
            finite(v.latitude_delta.map(|a| a.radians()));
            finite(v.longitude_delta.map(|a| a.radians()));
        }
        Typed::AltitudeDelta(v) => {
            check(v.time_delta, 0.0, f64::MAX);
            check(v.course.map(|a| a.radians()), 0.0, 2.0 * PI);
            finite(v.altitude_delta);
        }
        Typed::Alert(_) | Typed::AlertResponse(_) | Typed::AlertConfiguration(_) => {}
        Typed::AlertThreshold(v) => assert!(v.parameters.len() <= payload.len()),
        Typed::AlertValue(v) => assert!(v.values.len() <= payload.len()),
        Typed::AcInputStatus(v) => {
            assert!(v.lines.len() <= payload.len());
            for l in &v.lines {
                finite(l.voltage);
                finite(l.current);
                finite(l.real_power);
                assert!(l.power_factor.is_none_or(|p| p.abs() <= 1.0));
            }
        }
        Typed::AcOutputStatus(v) => {
            assert!(v.lines.len() <= payload.len());
            for l in &v.lines {
                finite(l.voltage);
                finite(l.current);
                finite(l.real_power);
                assert!(l.power_factor.is_none_or(|p| p.abs() <= 1.0));
            }
        }
        Typed::AcPower(v) => {
            finite(v.rms_current);
            finite(v.power);
        }
        Typed::AcVoltage(v) => {
            finite(v.line_to_neutral);
            finite(v.line_to_line);
            finite(v.frequency);
        }
        Typed::ConverterStatus(_) => {}
        Typed::DcVoltageCurrent(v) => {
            finite(v.voltage);
            finite(v.current);
        }
        Typed::ChargerStatus(v) => finite(v.equalization_time_remaining),
        Typed::ChargerConfiguration(v) => {
            assert!(v.charge_current_limit.is_none_or(|r| (0.0..=1.0).contains(&r)));
            finite(v.equalize_time);
        }
        Typed::InverterConfiguration(v) => {
            finite(v.load_sense_threshold);
            finite(v.load_sense_interval);
        }
        Typed::BatteryConfiguration(v) => {
            finite(v.capacity);
            finite(v.peukert_exponent);
            assert!(v.charge_efficiency.is_none_or(|r| (0.0..=1.0).contains(&r)));
        }
        Typed::InverterStatus(_) | Typed::AgsConfiguration(_) | Typed::AgsStatus(_) => {}
        Typed::LoadController(_) | Typed::SwitchBankStatus(_) | Typed::SwitchBankControl(_) => {}
        Typed::EnergyStorageStatus(v) => {
            assert!(v.state_of_charge.is_none_or(|r| (0.0..=1.0).contains(&r)));
        }
        Typed::ElectricDriveStatus(_)
        | Typed::ElectricDriveInformation(_)
        | Typed::EnergyStorageInformation(_)
        | Typed::VesselTripParameters(_)
        | Typed::EngineTripParameters(_) => {}
        Typed::WindlassControl(_) => {}
        Typed::WindlassOperatingStatus(v) => {
            if let Some(events) = v.events {
                assert!(events.flags().len() <= 5);
            }
        }
        Typed::WindlassMonitoringStatus(v) => {
            if let Some(events) = v.events {
                assert!(events.flags().len() <= 4);
            }
        }
        Typed::TideStation(v) => assert!(v.station_name.as_ref().is_none_or(|t| !t.is_empty())),
        Typed::SalinityStation(_) => {}
        Typed::CurrentStation(v) => check(v.direction.map(|a| a.radians()), 0.0, 2.0 * PI),
        Typed::MeteorologicalStation(v) => {
            check(v.wind_direction.map(|a| a.radians()), 0.0, 2.0 * PI);
        }
        Typed::MooredBuoyStation(v) => {
            check(v.wind_direction.map(|a| a.radians()), 0.0, 2.0 * PI);
        }
        Typed::AlertText(v) => {
            for text in [&v.description, &v.location] {
                assert!(text.as_ref().is_none_or(|t| !t.is_empty()));
            }
        }
        Typed::HeadingTrackControl(v) => {
            check(v.commanded_rudder_angle.map(|a| a.radians()), -PI, PI);
            check(v.heading_to_steer.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.track.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.vessel_heading.map(|a| a.radians()), 0.0, 2.0 * PI);
            check(v.rudder_limit.map(|a| a.radians()), -PI, PI);
            check(v.off_heading_limit.map(|a| a.radians()), -PI, PI);
            finite(v.radius_of_turn_order);
            finite(v.rate_of_turn_order);
            finite(v.off_track_limit);
        }
        Typed::GnssDops(v) => {
            check(v.hdop, 0.0, f64::MAX);
            check(v.vdop, 0.0, f64::MAX);
            check(v.tdop, 0.0, f64::MAX);
        }
    }
});
