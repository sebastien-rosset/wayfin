//! This computer as a Bluetooth Low Energy peripheral (ADR-0047): one service, a characteristic
//! that others write to and others that they are notified on. What the bytes mean is the caller's.
//!
//! macOS and Linux (BlueZ); Windows is not done (#1021). The computer's Bluetooth belongs to the process: after a
//! [`Peripheral`] has been dropped, another cannot be offered until the program starts again.

use std::sync::mpsc::{Receiver, SyncSender};

/// How many writes wait for the caller. A full queue loses the newest, which the writer of a
/// confirmed protocol sends again.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const WAITING: usize = 4096;

/// What to offer.
#[derive(Debug, Clone)]
pub struct Offer {
    /// The name that is advertised.
    pub name: &'static str,
    /// The service.
    pub service: u128,
    /// The characteristic that is written to, without a response.
    pub written: u128,
    /// The characteristics that subscribers are notified on.
    pub notified: &'static [u128],
}

/// What is heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// Another device wrote these bytes.
    Written(Vec<u8>),
    /// Something is wrong, in words for the user. It may pass, as Bluetooth being off does.
    Problem(String),
}

/// An offered service, until it is dropped.
#[derive(Debug)]
pub struct Peripheral {
    heard: Receiver<Heard>,
    notify: SyncSender<(u128, Vec<u8>)>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    _stop: radio::Stop,
}

impl Peripheral {
    /// What has been heard.
    #[must_use]
    pub fn heard(&self) -> &Receiver<Heard> {
        &self.heard
    }

    /// Notifies the subscribers of one of the offered characteristics. A value is lost when the
    /// radio is far behind.
    pub fn notify(&self, characteristic: u128, value: Vec<u8>) {
        let _ = self.notify.try_send((characteristic, value));
    }
}

/// Offers a service.
///
/// # Errors
///
/// When this system is not supported, or the thread cannot be started. What goes wrong later is
/// heard.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn offer(_offer: Offer) -> Result<Peripheral, String> {
    Err("Bluetooth is not supported on this system yet".to_owned())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use radio::offer;

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod radio;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod serve;
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests;
