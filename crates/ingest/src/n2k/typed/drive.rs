//! Typed values of electric drives and their energy storage (SPEC-0056).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::Decoded;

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

pub(super) fn electric_drive_status(_d: &Decoded<'_>) -> ElectricDriveStatus {
    ElectricDriveStatus {
        identifier: None,
        operating_mode: None,
        motor_temperature: None,
        inverter_temperature: None,
        coolant_temperature: None,
        gear_temperature: None,
        shaft_torque: None,
    }
}

pub(super) fn energy_storage_status(_d: &Decoded<'_>) -> EnergyStorageStatus {
    EnergyStorageStatus {
        identifier: None,
        state_of_charge: None,
        time_remaining: None,
        highest_cell_temperature: None,
        lowest_cell_temperature: None,
        average_cell_temperature: None,
        max_discharge_current: None,
        max_charge_current: None,
        cooling_system_status: None,
        heating_system_status: None,
    }
}

pub(super) fn electric_drive_information(_d: &Decoded<'_>) -> ElectricDriveInformation {
    ElectricDriveInformation {
        identifier: None,
        motor_type: None,
        voltage_rating: None,
        maximum_continuous_power: None,
        maximum_boost_power: None,
        maximum_motor_temperature: None,
        rated_speed: None,
        maximum_controller_temperature: None,
        shaft_torque_rating: None,
        derating_voltage: None,
        cut_off_voltage: None,
        motor_hours: None,
    }
}

pub(super) fn energy_storage_information(_d: &Decoded<'_>) -> EnergyStorageInformation {
    EnergyStorageInformation {
        identifier: None,
        motor_type: None,
        storage_chemistry: None,
        derating_temperature_high: None,
        shut_off_temperature_high: None,
        derating_temperature_low: None,
        shut_off_temperature_low: None,
        usable_energy: None,
        state_of_health: None,
        cycle_count: None,
        full_status: None,
        empty_status: None,
        maximum_charge: None,
        minimum_charge: None,
    }
}

#[cfg(test)]
mod tests;
