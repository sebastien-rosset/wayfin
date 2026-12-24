//! Alerts that other devices raise (SPEC-0111): from what a device says of its alerts, and the time,
//! to what is to be raised or ended. Pure.

use std::time::Duration;

use engine_api::{Monotonic, Priority};

use crate::alerts::Alerts;

/// The kind of every alert of a device.
pub const KIND: &str = "device.alert";
/// How long a device goes without an alert message before what it raised is unknown.
pub const SILENT_AFTER: Duration = Duration::from_secs(60);
/// Most live alerts of one device.
pub const MAX_LIVE: usize = 32;
/// Most alerts that are remembered, live or not.
pub const MAX_FOLLOWED: usize = 512;
/// The most characters of a text that are kept.
pub const MAX_TEXT: usize = 200;

/// What a device says of one of its alerts.
#[derive(Debug, Clone, PartialEq)]
pub enum Says {
    /// It is so.
    Active {
        /// How urgent.
        priority: Priority,
        /// In the device's words, if this message has them.
        text: Option<String>,
        /// Whether the device says someone there has acknowledged it.
        acknowledged: bool,
    },
    /// It is over.
    Over,
    /// Its words.
    Text(String),
    /// Nothing that changes it, such as a test.
    Nothing,
}

/// One message about an alert.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceReport {
    /// The device, as the names of its sources start.
    pub device: String,
    /// What of the device it is about.
    pub about: String,
    /// The device's number for the alert.
    pub number: u32,
    /// What it says.
    pub says: Says,
}

/// What is remembered of the alerts of devices.
#[derive(Debug, Default)]
pub struct DeviceAlerts {}

impl DeviceAlerts {
    /// Takes one message. Returns the device when it has one alert too many, the first time.
    pub fn report(
        &mut self,
        report: DeviceReport,
        alerts: &mut Alerts,
        at: Monotonic,
    ) -> Option<String> {
        None
    }

    /// Takes note that the devices whose names start like these cannot be heard: their connection
    /// dropped or was taken away, or an address claim renamed them.
    pub fn lost(&mut self, prefixes: &[String], alerts: &mut Alerts, at: Monotonic) {}

    /// Does what is due at `now`.
    pub fn tick(&mut self, alerts: &mut Alerts, now: Monotonic) {}
}

#[cfg(test)]
mod tests;
