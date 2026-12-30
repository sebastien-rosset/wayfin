//! The devices of a bus that have said what they are (SPEC-0081).

use crate::SourceId;

/// A device of an NMEA 2000 bus, as it names itself in PGN 126996.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusDevice {
    /// The device, as the names of its sources start: `nmea2000:<connection>:<device>`.
    pub device: SourceId,
    /// The product's name, its model identifier.
    pub product: String,
    /// Its serial code, which tells two of the same product apart.
    pub serial: Option<String>,
}

impl BusDevice {
    /// Whether `source` is one of this device's.
    #[must_use]
    pub fn owns(&self, source: &SourceId) -> bool {
        source
            .as_str()
            .strip_prefix(self.device.as_str())
            .is_some_and(|rest| rest.starts_with([':', '.']))
    }
}
