//! Typed values of electric drives and their energy storage (SPEC-0056).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::messages::Message;
use super::{Typed, small};

/// PGN 127490: the state of an electric drive now.
#[derive(Debug, Clone, PartialEq)]
pub struct ElectricDriveStatus {
    /// The inverter or motor identifier, as sent.
    pub identifier: Option<u8>,
    /// The operating mode, as sent: the database names no values.
    pub operating_mode: Option<u8>,
    /// Kelvin.
    pub motor_temperature: Option<f64>,
    /// Kelvin.
    pub inverter_temperature: Option<f64>,
    /// Kelvin.
    pub coolant_temperature: Option<f64>,
    /// Kelvin.
    pub gear_temperature: Option<f64>,
    /// As sent: the database names no unit.
    pub shaft_torque: Option<u16>,
}

/// PGN 127491: the state of an electric energy store now.
#[derive(Debug, Clone, PartialEq)]
pub struct EnergyStorageStatus {
    /// The energy storage identifier, as sent.
    pub identifier: Option<u8>,
    /// A ratio, 0 to 1.
    pub state_of_charge: Option<f64>,
    /// Seconds at the current rate of discharge.
    pub time_remaining: Option<f64>,
    /// Kelvin.
    pub highest_cell_temperature: Option<f64>,
    /// Kelvin.
    pub lowest_cell_temperature: Option<f64>,
    /// Kelvin.
    pub average_cell_temperature: Option<f64>,
    /// Amperes, signed as sent.
    pub max_discharge_current: Option<f64>,
    /// Amperes, signed as sent.
    pub max_charge_current: Option<f64>,
    /// As sent: the database names no values.
    pub cooling_system_status: Option<u8>,
    /// As sent: the database names no values.
    pub heating_system_status: Option<u8>,
}

/// PGN 127494: the ratings of an electric drive.
#[derive(Debug, Clone, PartialEq)]
pub struct ElectricDriveInformation {
    /// The inverter or motor identifier, as sent.
    pub identifier: Option<u8>,
    /// As sent: the database names no values.
    pub motor_type: Option<u8>,
    /// Volts.
    pub voltage_rating: Option<f64>,
    /// Watts.
    pub maximum_continuous_power: Option<f64>,
    /// Watts.
    pub maximum_boost_power: Option<f64>,
    /// Kelvin.
    pub maximum_motor_temperature: Option<f64>,
    /// Radians per second.
    pub rated_speed: Option<f64>,
    /// Kelvin.
    pub maximum_controller_temperature: Option<f64>,
    /// As sent: the database names no unit.
    pub shaft_torque_rating: Option<u16>,
    /// The DC voltage below which the drive derates, volts.
    pub derating_voltage: Option<f64>,
    /// The DC voltage at which the drive cuts off, volts.
    pub cut_off_voltage: Option<f64>,
    /// Seconds of running.
    pub motor_hours: Option<f64>,
}

/// PGN 127495: the ratings and health of an electric energy store.
#[derive(Debug, Clone, PartialEq)]
pub struct EnergyStorageInformation {
    /// The energy storage identifier, as sent.
    pub identifier: Option<u8>,
    /// As sent: the field has this name in the database, which names no values.
    pub motor_type: Option<u8>,
    /// Chemistry or conversion, as sent: the database names no values.
    pub storage_chemistry: Option<u8>,
    /// Kelvin.
    pub derating_temperature_high: Option<f64>,
    /// Kelvin.
    pub shut_off_temperature_high: Option<f64>,
    /// Kelvin.
    pub derating_temperature_low: Option<f64>,
    /// Kelvin.
    pub shut_off_temperature_low: Option<f64>,
    /// Joules.
    pub usable_energy: Option<f64>,
    /// As sent: the database names no unit.
    pub state_of_health: Option<u8>,
    /// Charge cycles.
    pub cycle_count: Option<u16>,
    /// As sent: the database names no values.
    pub full_status: Option<u8>,
    /// As sent: the database names no values.
    pub empty_status: Option<u8>,
    /// As sent: the database names no unit.
    pub maximum_charge: Option<u8>,
    /// As sent: the database names no unit.
    pub minimum_charge: Option<u8>,
}

/// The typed value of an electric drive message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::ElectricDriveStatusDynamic(m) => Typed::ElectricDriveStatus(ElectricDriveStatus {
            identifier: small(m.inverter_motor_identifier),
            operating_mode: small(m.operating_mode),
            motor_temperature: m.motor_temperature,
            inverter_temperature: m.inverter_temperature,
            coolant_temperature: m.coolant_temperature,
            gear_temperature: m.gear_temperature,
            shaft_torque: small(m.shaft_torque),
        }),
        Message::ElectricEnergyStorageStatusDynamic(m) => {
            Typed::EnergyStorageStatus(EnergyStorageStatus {
                identifier: small(m.energy_storage_identifier),
                state_of_charge: m.state_of_charge,
                time_remaining: m.time_remaining,
                highest_cell_temperature: m.highest_cell_temperature,
                lowest_cell_temperature: m.lowest_cell_temperature,
                average_cell_temperature: m.average_cell_temperature,
                max_discharge_current: m.max_discharge_current,
                max_charge_current: m.max_charge_current,
                cooling_system_status: small(m.cooling_system_status),
                heating_system_status: small(m.heating_system_status),
            })
        }
        Message::ElectricDriveInformation(m) => {
            Typed::ElectricDriveInformation(ElectricDriveInformation {
                identifier: small(m.inverter_motor_identifier),
                motor_type: small(m.motor_type),
                voltage_rating: m.motor_voltage_rating,
                maximum_continuous_power: m.maximum_continuous_motor_power,
                maximum_boost_power: m.maximum_boost_motor_power,
                maximum_motor_temperature: m.maximum_motor_temperature_rating,
                rated_speed: m.rated_motor_speed,
                maximum_controller_temperature: m.maximum_controller_temperature_rating,
                shaft_torque_rating: small(m.motor_shaft_torque_rating),
                derating_voltage: m.motor_dc_voltage_derating_threshold,
                cut_off_voltage: m.motor_dc_voltage_cut_off_threshold,
                motor_hours: m.drive_motor_hours,
            })
        }
        Message::ElectricEnergyStorageInformation(m) => {
            Typed::EnergyStorageInformation(EnergyStorageInformation {
                identifier: small(m.energy_storage_identifier),
                motor_type: small(m.motor_type),
                storage_chemistry: small(m.storage_chemistry_conversion),
                derating_temperature_high: m.maximum_temperature_derating,
                shut_off_temperature_high: m.maximum_temperature_shut_off,
                derating_temperature_low: m.minimum_temperature_derating,
                shut_off_temperature_low: m.minimum_temperature_shut_off,
                usable_energy: m.usable_battery_energy,
                state_of_health: small(m.state_of_health),
                cycle_count: small(m.battery_cycle_counter),
                full_status: small(m.battery_full_status),
                empty_status: small(m.battery_empty_status),
                maximum_charge: small(m.maximum_charge_soc),
                minimum_charge: small(m.minimum_charge_soc),
            })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
