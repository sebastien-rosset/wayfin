//! This computer as a Bluetooth Low Energy peripheral (ADR-0047): one service, a characteristic
//! that others write to and one that they are notified on. What the bytes mean is the caller's.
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
    /// The characteristic that subscribers are notified on.
    pub notified: u128,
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
    notify: SyncSender<Vec<u8>>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    _stop: radio::Stop,
}

impl Peripheral {
    /// What has been heard.
    #[must_use]
    pub fn heard(&self) -> &Receiver<Heard> {
        &self.heard
    }

    /// Notifies the subscribers. A value is lost when the radio is far behind.
    pub fn notify(&self, value: Vec<u8>) {
        let _ = self.notify.try_send(value);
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
mod radio {
    use std::mem::ManuallyDrop;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use ble_peripheral_rust::gatt::characteristic::Characteristic;
    use ble_peripheral_rust::gatt::peripheral_event::{
        PeripheralEvent, RequestResponse, WriteRequestResponse,
    };
    use ble_peripheral_rust::gatt::properties::{AttributePermission, CharacteristicProperty};
    use ble_peripheral_rust::gatt::service::Service;
    use ble_peripheral_rust::{Peripheral as Radio, PeripheralImpl};
    use uuid::Uuid;

    use super::{Heard, Offer, Peripheral, WAITING};

    /// How often the thread looks for a value to notify, and whether to stop.
    const LOOK: Duration = Duration::from_millis(100);
    /// How long Bluetooth may take to come on before the user is told.
    const PATIENCE: Duration = Duration::from_secs(10);

    /// Stops the thread when dropped.
    #[derive(Debug)]
    pub(super) struct Stop {
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Drop for Stop {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(thread) = self.thread.take() {
                // A panic has been printed where it happened.
                let _ = thread.join();
            }
        }
    }

    /// Offers a service.
    ///
    /// # Errors
    ///
    /// When the thread cannot be started. What goes wrong later is heard.
    pub fn offer(offer: Offer) -> Result<Peripheral, String> {
        let (said, heard) = mpsc::sync_channel(WAITING);
        let (notify, values) = mpsc::sync_channel(64);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        // The crate's interface is asynchronous: its runtime stays on this thread (ADR-0047).
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .map_err(|error| error.to_string())?;
        let thread = std::thread::Builder::new()
            .name("bluetooth".to_owned())
            .spawn(move || {
                if let Err(why) = runtime.block_on(serve(&offer, &said, &values, &stopped)) {
                    let _ = said.try_send(Heard::Problem(why));
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Peripheral {
            heard,
            notify,
            _stop: Stop {
                stop,
                thread: Some(thread),
            },
        })
    }

    async fn serve(
        offer: &Offer,
        said: &SyncSender<Heard>,
        values: &Receiver<Vec<u8>>,
        stop: &AtomicBool,
    ) -> Result<(), String> {
        let (sender, mut events) = tokio::sync::mpsc::channel(256);
        // The crate's own thread spins when its channel closes, so the radio is never dropped,
        // however this ends.
        // A Mac refuses a program that may not use Bluetooth; Linux, one with no adapter or no
        // BlueZ service.
        let mut radio = ManuallyDrop::new(Radio::new(sender).await.map_err(|error| {
            let error = error.to_string().replace('*', "");
            let error = error.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("Bluetooth cannot be used: {error}")
        })?);
        let started = Instant::now();
        let mut told = false;
        while !radio
            .is_powered()
            .await
            .map_err(|error| error.to_string())?
        {
            if stop.load(Ordering::Acquire) {
                return Ok(());
            }
            if !told && started.elapsed() >= PATIENCE {
                told = true;
                let _ = said.try_send(Heard::Problem(
                    "Bluetooth is off, or this program may not use it".to_owned(),
                ));
            }
            tokio::time::sleep(LOOK).await;
        }
        let characteristic = |uuid, property, permission| Characteristic {
            uuid: Uuid::from_u128(uuid),
            properties: vec![property],
            permissions: vec![permission],
            value: None,
            descriptors: vec![],
        };
        radio
            .add_service(&Service {
                uuid: Uuid::from_u128(offer.service),
                primary: true,
                characteristics: vec![
                    characteristic(
                        offer.notified,
                        CharacteristicProperty::Notify,
                        AttributePermission::Readable,
                    ),
                    characteristic(
                        offer.written,
                        CharacteristicProperty::WriteWithoutResponse,
                        AttributePermission::Writeable,
                    ),
                ],
            })
            .await
            .map_err(|error| error.to_string())?;
        radio
            .start_advertising(offer.name, &[Uuid::from_u128(offer.service)])
            .await
            .map_err(|error| error.to_string())?;
        let mut off = false;
        while !stop.load(Ordering::Acquire) {
            match tokio::time::timeout(LOOK, events.recv()).await {
                // Bluetooth turned off stops the advertising and keeps the service.
                Ok(Some(PeripheralEvent::StateUpdate { is_powered: false })) => {
                    off = true;
                    let _ = said.try_send(Heard::Problem("Bluetooth is off".to_owned()));
                }
                Ok(Some(PeripheralEvent::StateUpdate { is_powered: true })) if off => {
                    off = false;
                    radio
                        .start_advertising(offer.name, &[Uuid::from_u128(offer.service)])
                        .await
                        .map_err(|error| error.to_string())?;
                }
                Ok(Some(PeripheralEvent::WriteRequest {
                    request,
                    value,
                    responder,
                    ..
                })) => {
                    if request.characteristic == Uuid::from_u128(offer.written) {
                        // A full queue loses it, and it is written again.
                        let _ = said.try_send(Heard::Written(value));
                    }
                    // A failed answer only means the request is gone.
                    let _ = responder.send(WriteRequestResponse {
                        response: RequestResponse::Success,
                    });
                }
                Ok(Some(_)) | Err(_) => {}
                Ok(None) => return Err("Bluetooth stopped".to_owned()),
            }
            loop {
                match values.try_recv() {
                    Ok(value) => radio
                        .update_characteristic(Uuid::from_u128(offer.notified), value)
                        .await
                        .map_err(|error| error.to_string())?,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Ok(()),
                }
            }
        }
        let _ = radio.stop_advertising().await;
        Ok(())
    }
}
