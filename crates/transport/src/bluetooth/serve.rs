//! What is done with the radio while a service is offered. The radio itself is behind [`Radio`].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError};
use std::time::{Duration, Instant};

use super::{Heard, Offer};

/// How often the thread looks for a value to notify, and whether to stop.
const LOOK: Duration = Duration::from_millis(100);

/// What the radio says.
#[derive(Debug)]
pub(super) enum Event {
    /// Bluetooth came on or went off.
    Power(bool),
    /// Another device wrote to a characteristic.
    Written {
        characteristic: u128,
        value: Vec<u8>,
    },
    /// Anything else.
    Other,
}

/// What is asked of the radio.
pub(super) trait Radio {
    async fn powered(&mut self) -> Result<bool, String>;
    async fn add_service(&mut self, offer: &Offer) -> Result<(), String>;
    async fn advertise(&mut self, offer: &Offer) -> Result<(), String>;
    async fn stop_advertising(&mut self);
    async fn notify(&mut self, characteristic: u128, value: Vec<u8>) -> Result<(), String>;
    /// The next event, or nothing when there will be no more. Safe to stop waiting for.
    async fn next(&mut self) -> Option<Event>;
}

/// Offers the service until `stop`, or until nobody is left to notify for. The user is told after
/// `patience` that Bluetooth has not come on.
pub(super) async fn serve(
    radio: &mut impl Radio,
    offer: &Offer,
    said: &SyncSender<Heard>,
    values: &Receiver<(u128, Vec<u8>)>,
    stop: &AtomicBool,
    patience: Duration,
) -> Result<(), String> {
    let started = Instant::now();
    let mut told = false;
    while !radio.powered().await? {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        if !told && started.elapsed() >= patience {
            told = true;
            let _ = said.try_send(Heard::Problem(
                "Bluetooth is off, or this program may not use it".to_owned(),
            ));
        }
        tokio::time::sleep(LOOK).await;
    }
    radio.add_service(offer).await?;
    radio.advertise(offer).await?;
    let mut off = false;
    while !stop.load(Ordering::Acquire) {
        match tokio::time::timeout(LOOK, radio.next()).await {
            // Bluetooth turned off stops the advertising and keeps the service.
            Ok(Some(Event::Power(false))) => {
                off = true;
                let _ = said.try_send(Heard::Problem("Bluetooth is off".to_owned()));
            }
            Ok(Some(Event::Power(true))) if off => {
                off = false;
                radio.advertise(offer).await?;
            }
            Ok(Some(Event::Written {
                characteristic,
                value,
            })) => {
                if characteristic == offer.written {
                    // A full queue loses it, and it is written again.
                    let _ = said.try_send(Heard::Written(value));
                }
            }
            Ok(Some(_)) | Err(_) => {}
            Ok(None) => return Err("Bluetooth stopped".to_owned()),
        }
        loop {
            match values.try_recv() {
                Ok((characteristic, value)) => radio.notify(characteristic, value).await?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
    }
    radio.stop_advertising().await;
    Ok(())
}

#[cfg(test)]
mod tests;
