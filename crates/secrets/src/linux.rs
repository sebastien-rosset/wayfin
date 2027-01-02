//! The stores of Linux: systemd's credential service, then the desktop's Secret Service.

pub(crate) mod secret_service;
pub(crate) mod systemd;

#[cfg(test)]
mod tests;

use crate::Store;

pub(crate) fn stores() -> Vec<Box<dyn Store>> {
    vec![
        Box::new(systemd::Systemd::at(systemd::SOCKET.into())),
        Box::new(secret_service::SecretServiceStore),
    ]
}
