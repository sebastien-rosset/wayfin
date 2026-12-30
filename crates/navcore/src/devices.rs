//! The bus devices that have said what they are (SPEC-0081), as readers see them.

use std::sync::Arc;

use engine_api::BusDevice;

use crate::store::SnapshotCell;

/// Where the bus devices are published.
pub type DevicesCell = SnapshotCell<Vec<BusDevice>>;

/// The devices of every connection.
#[derive(Debug)]
pub struct Devices {
    cell: DevicesCell,
}

impl Default for Devices {
    fn default() -> Self {
        Self {
            cell: SnapshotCell::new(Arc::default()),
        }
    }
}

impl Devices {
    /// Where readers load them.
    pub fn cell(&self) -> DevicesCell {
        self.cell.clone()
    }

    /// Publishes these in the order of their names, when they are not what was published last.
    pub fn publish(&mut self, mut devices: Vec<BusDevice>) {
        devices.sort_by(|a, b| a.device.cmp(&b.device));
        if *self.cell.load() != devices {
            self.cell.store(Arc::new(devices));
        }
    }
}
