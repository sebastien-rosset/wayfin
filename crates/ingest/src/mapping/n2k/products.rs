//! What the devices of one connection say they are (SPEC-0081, criteria 11 to 13).

use engine_api::{BusDevice, SourceId};

use super::{Device, MAX_NAMES, Mapper, own_prefix, typed};
use crate::n2k::Message;
use crate::n2k::typed::Typed;

/// ISO product information.
pub const PRODUCT_INFORMATION: u32 = 126_996;

/// What a device said it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Product {
    name: String,
    serial: Option<String>,
}

/// A string of the bus as it is given to a client: no control characters, and not empty.
fn text(sent: Option<String>) -> Option<String> {
    let kept: String = sent?.chars().filter(|c| !c.is_control()).collect();
    let kept = kept.trim();
    (!kept.is_empty()).then(|| kept.to_owned())
}

impl Mapper {
    /// Takes note of what a device says it is. Any other message, and one that does not decode,
    /// changes nothing.
    pub fn product(&mut self, message: &Message) {
        if message.pgn != PRODUCT_INFORMATION {
            return;
        }
        let Some(Typed::ProductInformation(said)) = typed(message.pgn, &message.data) else {
            return;
        };
        let device = self.device(message.source);
        let Some(name) = text(said.model_id) else {
            self.products.remove(&device);
            return;
        };
        if self.products.len() < MAX_NAMES || self.products.contains_key(&device) {
            let serial = text(said.model_serial);
            self.products.insert(device, Product { name, serial });
        }
    }

    /// The devices of this connection that are there and have said what they are.
    pub fn devices(&self) -> impl Iterator<Item = BusDevice> + '_ {
        let prefix = own_prefix(&self.origin);
        self.products
            .iter()
            // A NAME that no address holds is not on the bus.
            .filter(|(device, _)| match device {
                Device::Name(name) => self.names.values().any(|held| held == name),
                Device::Address(_) => true,
            })
            .map(move |(device, product)| BusDevice {
                device: SourceId::new(&format!("{prefix}{device}")),
                product: product.name.clone(),
                serial: product.serial.clone(),
            })
    }
}
