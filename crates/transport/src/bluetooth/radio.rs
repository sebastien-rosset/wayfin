//! The computer's radio. Only calls to it are here: what is decided is in `serve`, and nothing here
//! is tested without an adapter.

use std::mem::ManuallyDrop;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use ble_peripheral_rust::gatt::characteristic::Characteristic;
use ble_peripheral_rust::gatt::peripheral_event::{
    PeripheralEvent, RequestResponse, WriteRequestResponse,
};
use ble_peripheral_rust::gatt::properties::{AttributePermission, CharacteristicProperty};
use ble_peripheral_rust::gatt::service::Service;
use ble_peripheral_rust::{Peripheral as Crate, PeripheralImpl};
use uuid::Uuid;

use super::serve::{Event, Radio, serve};
use super::{Heard, Offer, Peripheral, WAITING};

/// How long Bluetooth may take to come on before the user is told.
const PATIENCE: Duration = Duration::from_secs(10);

/// Stops the thread when dropped.
#[derive(Debug, Default)]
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
            let ended = runtime.block_on(async {
                let mut adapter = Adapter::open().await?;
                serve(&mut adapter, &offer, &said, &values, &stopped, PATIENCE).await
            });
            if let Err(why) = ended {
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

/// The crate's peripheral and its events.
struct Adapter {
    // The crate's own thread spins when its channel closes, so the radio is never dropped, however
    // this ends.
    radio: ManuallyDrop<Crate>,
    events: tokio::sync::mpsc::Receiver<PeripheralEvent>,
}

impl Adapter {
    /// A Mac refuses a program that may not use Bluetooth; Linux, one with no adapter or no BlueZ
    /// service.
    async fn open() -> Result<Self, String> {
        let (sender, events) = tokio::sync::mpsc::channel(256);
        let radio = Crate::new(sender).await.map_err(|error| {
            let error = error.to_string().replace('*', "");
            let error = error.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("Bluetooth cannot be used: {error}")
        })?;
        Ok(Self {
            radio: ManuallyDrop::new(radio),
            events,
        })
    }
}

impl Radio for Adapter {
    async fn powered(&mut self) -> Result<bool, String> {
        self.radio
            .is_powered()
            .await
            .map_err(|error| error.to_string())
    }

    async fn add_service(&mut self, offer: &Offer) -> Result<(), String> {
        let characteristic = |uuid, property, permission| Characteristic {
            uuid: Uuid::from_u128(uuid),
            properties: vec![property],
            permissions: vec![permission],
            value: None,
            descriptors: vec![],
        };
        let mut characteristics: Vec<Characteristic> = offer
            .notified
            .iter()
            .map(|&uuid| {
                characteristic(
                    uuid,
                    CharacteristicProperty::Notify,
                    AttributePermission::Readable,
                )
            })
            .collect();
        characteristics.push(characteristic(
            offer.written,
            CharacteristicProperty::WriteWithoutResponse,
            AttributePermission::Writeable,
        ));
        self.radio
            .add_service(&Service {
                uuid: Uuid::from_u128(offer.service),
                primary: true,
                characteristics,
            })
            .await
            .map_err(|error| error.to_string())
    }

    async fn advertise(&mut self, offer: &Offer) -> Result<(), String> {
        self.radio
            .start_advertising(offer.name, &[Uuid::from_u128(offer.service)])
            .await
            .map_err(|error| error.to_string())
    }

    async fn stop_advertising(&mut self) {
        let _ = self.radio.stop_advertising().await;
    }

    async fn notify(&mut self, characteristic: u128, value: Vec<u8>) -> Result<(), String> {
        self.radio
            .update_characteristic(Uuid::from_u128(characteristic), value)
            .await
            .map_err(|error| error.to_string())
    }

    async fn next(&mut self) -> Option<Event> {
        Some(match self.events.recv().await? {
            PeripheralEvent::StateUpdate { is_powered } => Event::Power(is_powered),
            PeripheralEvent::WriteRequest {
                request,
                value,
                responder,
                ..
            } => {
                // A failed answer only means the request is gone.
                let _ = responder.send(WriteRequestResponse {
                    response: RequestResponse::Success,
                });
                Event::Written {
                    characteristic: request.characteristic.as_u128(),
                    value,
                }
            }
            _ => Event::Other,
        })
    }
}
