//! Typed values of electric drives and their energy storage (SPEC-0056).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::Decoded;
use super::environment::bounded;
use super::network::whole;
use super::number;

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

pub(super) fn electric_drive_status(d: &Decoded<'_>) -> ElectricDriveStatus {
    ElectricDriveStatus {
        identifier: whole(d, "inverterMotorIdentifier"),
        operating_mode: whole(d, "operatingMode"),
        motor_temperature: number(d, "motorTemperature"),
        inverter_temperature: number(d, "inverterTemperature"),
        coolant_temperature: number(d, "coolantTemperature"),
        gear_temperature: number(d, "gearTemperature"),
        shaft_torque: whole(d, "shaftTorque"),
    }
}

pub(super) fn energy_storage_status(d: &Decoded<'_>) -> EnergyStorageStatus {
    EnergyStorageStatus {
        identifier: whole(d, "energyStorageIdentifier"),
        state_of_charge: bounded(number(d, "stateOfCharge"), 0.0, 1.0),
        time_remaining: number(d, "timeRemaining"),
        highest_cell_temperature: number(d, "highestCellTemperature"),
        lowest_cell_temperature: number(d, "lowestCellTemperature"),
        average_cell_temperature: number(d, "averageCellTemperature"),
        max_discharge_current: number(d, "maxDischargeCurrent"),
        max_charge_current: number(d, "maxChargeCurrent"),
        cooling_system_status: whole(d, "coolingSystemStatus"),
        heating_system_status: whole(d, "heatingSystemStatus"),
    }
}

pub(super) fn electric_drive_information(d: &Decoded<'_>) -> ElectricDriveInformation {
    ElectricDriveInformation {
        identifier: whole(d, "inverterMotorIdentifier"),
        motor_type: whole(d, "motorType"),
        voltage_rating: number(d, "motorVoltageRating"),
        maximum_continuous_power: number(d, "maximumContinuousMotorPower"),
        maximum_boost_power: number(d, "maximumBoostMotorPower"),
        maximum_motor_temperature: number(d, "maximumMotorTemperatureRating"),
        rated_speed: number(d, "ratedMotorSpeed"),
        maximum_controller_temperature: number(d, "maximumControllerTemperatureRating"),
        shaft_torque_rating: whole(d, "motorShaftTorqueRating"),
        derating_voltage: number(d, "motorDcVoltageDeratingThreshold"),
        cut_off_voltage: number(d, "motorDcVoltageCutOffThreshold"),
        motor_hours: number(d, "driveMotorHours"),
    }
}

pub(super) fn energy_storage_information(d: &Decoded<'_>) -> EnergyStorageInformation {
    EnergyStorageInformation {
        identifier: whole(d, "energyStorageIdentifier"),
        motor_type: whole(d, "motorType"),
        storage_chemistry: whole(d, "storageChemistryConversion"),
        derating_temperature_high: number(d, "maximumTemperatureDerating"),
        shut_off_temperature_high: number(d, "maximumTemperatureShutOff"),
        derating_temperature_low: number(d, "minimumTemperatureDerating"),
        shut_off_temperature_low: number(d, "minimumTemperatureShutOff"),
        usable_energy: number(d, "usableBatteryEnergy"),
        state_of_health: whole(d, "stateOfHealth"),
        cycle_count: whole(d, "batteryCycleCounter"),
        full_status: whole(d, "batteryFullStatus"),
        empty_status: whole(d, "batteryEmptyStatus"),
        maximum_charge: whole(d, "maximumChargeSoc"),
        minimum_charge: whole(d, "minimumChargeSoc"),
    }
}

#[cfg(test)]
mod tests;
