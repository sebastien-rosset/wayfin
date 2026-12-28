//! What ALF, ALC and ALA say of a device's alerts (SPEC-0180). Pure.

use std::collections::VecDeque;
use std::time::Duration;

use engine_api::{DeviceReport, DeviceSays, Priority};

use super::{Received, Rejection};
use crate::mapping::{Origin, source};
use crate::nmea0183::parse::{Ala, Alc, AlertKey, AlertPriority, AlertState, Alf, Talker};

/// How long a first sentence waits for its second.
const PAIR_WITHIN: Duration = Duration::from_secs(3);
/// Most first sentences that wait on one connection.
const MAX_WAITING: usize = 8;

/// The first sentence of an ALF of two, whose second has yet to come.
#[derive(Debug)]
struct First {
    at: Duration,
    message_id: Option<u8>,
    device: String,
    about: String,
    number: u32,
    text: String,
}

/// The first halves of two-sentence ALFs.
#[derive(Debug, Default)]
pub(super) struct Pairs(VecDeque<First>);

fn device(origin: &Origin, talker: Talker) -> String {
    source(origin, talker.as_str(), "").as_str().to_owned()
}

fn about(alert: &AlertKey) -> String {
    let instance = alert.instance.map(|i| i.to_string()).unwrap_or_default();
    let manufacturer = alert.manufacturer.as_deref().unwrap_or_default();
    format!("alf:{manufacturer}:{instance}")
}

fn told(device: String, about: String, number: u32, says: DeviceSays) -> Received {
    Received::Alert(Box::new(DeviceReport {
        device,
        about,
        number,
        says,
    }))
}

impl Pairs {
    pub(super) fn alf(
        &mut self,
        at: Duration,
        alf: &Alf,
        origin: &Origin,
    ) -> Result<Received, Rejection> {
        let number = alf.alert.identifier.ok_or(Rejection::NoValues)?;
        let device = device(origin, alf.talker);
        self.0
            .retain(|first| at.saturating_sub(first.at) <= PAIR_WITHIN);
        // The second sentence has nothing but the rest of the text, so it is matched before anything
        // is asked of it.
        if alf.total_sentences == Some(2) && alf.number == Some(2) {
            let waiting = self.0.iter().position(|first| {
                first.device == device
                    && first.message_id == alf.message_id
                    && first.number == number
            });
            let first = waiting
                .and_then(|index| self.0.remove(index))
                .ok_or(Rejection::NoValues)?;
            let text = first.text + alf.text.as_deref().unwrap_or_default();
            return Ok(told(
                first.device,
                first.about,
                number,
                DeviceSays::Text(text),
            ));
        }
        let state = alf.state.ok_or(Rejection::NoValues)?;
        let about = about(&alf.alert);
        let says = match state {
            AlertState::RectifiedUnacknowledged | AlertState::Normal => DeviceSays::Over,
            AlertState::Unacknowledged
            | AlertState::Silenced
            | AlertState::Acknowledged
            | AlertState::Transferred => DeviceSays::Active {
                priority: match alf.priority {
                    Some(AlertPriority::Emergency) => Priority::Emergency,
                    // None stated is an alarm, as for ALR.
                    Some(AlertPriority::Alarm) | None => Priority::Alarm,
                    Some(AlertPriority::Warning) => Priority::Warning,
                    Some(AlertPriority::Caution) => Priority::Caution,
                },
                text: alf.text.clone(),
                acknowledged: matches!(state, AlertState::Acknowledged | AlertState::Transferred),
            },
        };
        if alf.total_sentences == Some(2) && matches!(says, DeviceSays::Active { .. }) {
            // Sent again, it takes the place of the one that waits.
            self.0.retain(|first| {
                (first.device.as_str(), first.message_id, first.number)
                    != (device.as_str(), alf.message_id, number)
            });
            if self.0.len() >= MAX_WAITING {
                self.0.pop_front();
            }
            self.0.push_back(First {
                at,
                message_id: alf.message_id,
                device: device.clone(),
                about: about.clone(),
                number,
                text: alf.text.clone().unwrap_or_default(),
            });
        }
        Ok(told(device, about, number, says))
    }
}

pub(super) fn alc(alc: &Alc, origin: &Origin) -> Result<Received, Rejection> {
    let device = device(origin, alc.talker);
    let listed: Vec<DeviceReport> = alc
        .entries
        .iter()
        .filter_map(|entry| {
            Some(DeviceReport {
                device: device.clone(),
                about: about(&entry.alert),
                number: entry.alert.identifier?,
                says: DeviceSays::Listed,
            })
        })
        .collect();
    if listed.is_empty() {
        return Err(Rejection::NoValues);
    }
    Ok(Received::AlertList(listed))
}

pub(super) fn ala(ala: &Ala, origin: &Origin) -> Result<Received, Rejection> {
    let (Some(number), Some(condition)) = (ala.alarm_type, ala.condition.as_deref()) else {
        return Err(Rejection::NoValues);
    };
    let instance = ala.instance.map(|i| i.to_string()).unwrap_or_default();
    let about = format!(
        "ala:{}:{}:{instance}",
        ala.system.as_deref().unwrap_or_default(),
        ala.subsystem.as_deref().unwrap_or_default(),
    );
    let says = if condition == "N" {
        DeviceSays::Over
    } else {
        DeviceSays::Active {
            // It states no priority.
            priority: Priority::Alarm,
            text: ala.message.clone(),
            acknowledged: ala.acknowledge_state.as_deref() == Some("A"),
        }
    };
    Ok(told(device(origin, ala.talker), about, number, says))
}
