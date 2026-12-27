//! Typed values for the network and identity PGNs (SPEC-0040).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here sends a request or claims an address: these are values read from the bus.

use super::messages::{Message, Named};
use super::satellites::non_empty;
use super::{Typed, small};

/// The answer of an acknowledgement (the database's `ISO_CONTROL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsoControl {
    /// 0: acknowledge.
    Ack,
    /// 1: negative acknowledge.
    Nak,
    /// 2: access denied.
    AccessDenied,
    /// 3: address busy.
    AddressBusy,
}

/// The class of a device (the database's `DEVICE_CLASS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceClass {
    /// 0: reserved for NMEA 2000 use.
    Reserved,
    /// 10: system tools.
    SystemTools,
    /// 20: safety systems.
    SafetySystems,
    /// 25: internetwork device.
    InternetworkDevice,
    /// 30: electrical distribution.
    ElectricalDistribution,
    /// 35: electrical generation.
    ElectricalGeneration,
    /// 40: steering and control surfaces.
    SteeringAndControlSurfaces,
    /// 50: propulsion.
    Propulsion,
    /// 60: navigation.
    Navigation,
    /// 70: communication.
    Communication,
    /// 75: sensor communication interface.
    SensorCommunicationInterface,
    /// 80: instrumentation and general systems.
    Instrumentation,
    /// 85: external environment.
    ExternalEnvironment,
    /// 90: internal environment.
    InternalEnvironment,
    /// 100: deck, cargo and fishing equipment systems.
    DeckCargoFishing,
    /// 110: human interface.
    HumanInterface,
    /// 120: display.
    Display,
    /// 125: entertainment.
    Entertainment,
}

/// The industry a device is made for (the database's `INDUSTRY_CODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndustryGroup {
    /// 0: global.
    Global,
    /// 1: highway.
    Highway,
    /// 2: agriculture.
    Agriculture,
    /// 3: construction.
    Construction,
    /// 4: marine industry.
    Marine,
    /// 5: industrial.
    Industrial,
}

/// The state of a CAN controller (the database's `CONTROLLER_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerState {
    /// 0: error active.
    ErrorActive,
    /// 1: error passive.
    ErrorPassive,
    /// 2: bus off.
    BusOff,
}

/// The state of a device (the database's `EQUIPMENT_STATUS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentStatus {
    /// 0: operational.
    Operational,
    /// 1: fault.
    Fault,
}

/// The certification level of a product (the database's `CERTIFICATION_LEVEL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CertificationLevel {
    /// 0: level A.
    A,
    /// 1: level B.
    B,
}

impl IsoControl {
    /// The control of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Ack,
            1 => Self::Nak,
            2 => Self::AccessDenied,
            3 => Self::AddressBusy,
            _ => return None,
        })
    }
}

impl DeviceClass {
    /// The class of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Reserved,
            10 => Self::SystemTools,
            20 => Self::SafetySystems,
            25 => Self::InternetworkDevice,
            30 => Self::ElectricalDistribution,
            35 => Self::ElectricalGeneration,
            40 => Self::SteeringAndControlSurfaces,
            50 => Self::Propulsion,
            60 => Self::Navigation,
            70 => Self::Communication,
            75 => Self::SensorCommunicationInterface,
            80 => Self::Instrumentation,
            85 => Self::ExternalEnvironment,
            90 => Self::InternalEnvironment,
            100 => Self::DeckCargoFishing,
            110 => Self::HumanInterface,
            120 => Self::Display,
            125 => Self::Entertainment,
            _ => return None,
        })
    }
}

impl IndustryGroup {
    /// The group of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Global,
            1 => Self::Highway,
            2 => Self::Agriculture,
            3 => Self::Construction,
            4 => Self::Marine,
            5 => Self::Industrial,
            _ => return None,
        })
    }
}

impl ControllerState {
    /// The state of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::ErrorActive,
            1 => Self::ErrorPassive,
            2 => Self::BusOff,
            _ => return None,
        })
    }
}

impl EquipmentStatus {
    /// The status of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        match code {
            0 => Some(Self::Operational),
            1 => Some(Self::Fault),
            _ => None,
        }
    }
}

impl CertificationLevel {
    /// The level of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        match code {
            0 => Some(Self::A),
            1 => Some(Self::B),
            _ => None,
        }
    }
}

/// PGN 59904.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsoRequest {
    /// The number of the PGN requested (Decision 4).
    pub pgn: Option<u32>,
}

/// PGN 59392.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsoAcknowledgement {
    /// The answer.
    pub control: Option<IsoControl>,
    /// The group function the answer is for, as sent.
    pub group_function: Option<u8>,
    /// The number of the PGN the answer is for (Decision 4).
    pub pgn: Option<u32>,
}

/// PGN 60928.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressClaim {
    /// The eight bytes of the message as one little-endian number (Decision 2).
    pub name: Option<u64>,
    /// The identity number given by the maker, as sent.
    pub unique_number: Option<u32>,
    /// The manufacturer code, as sent (Decision 1).
    pub manufacturer_code: Option<u16>,
    /// The ECU instance, as sent.
    pub ecu_instance: Option<u8>,
    /// The function instance, as sent.
    pub function_instance: Option<u8>,
    /// The device function, as sent (Decision 1).
    pub device_function: Option<u8>,
    /// The class of the device.
    pub device_class: Option<DeviceClass>,
    /// The instance of the device class, as sent.
    pub system_instance: Option<u8>,
    /// The industry the device is made for.
    pub industry_group: Option<IndustryGroup>,
    /// Whether the device can claim any address.
    pub arbitrary_address_capable: Option<bool>,
}

/// PGN 126993.
#[derive(Debug, Clone, PartialEq)]
pub struct Heartbeat {
    /// The first field, seconds, as the database names it (Decision 3).
    pub data_transmit_offset: Option<f64>,
    /// The counter of the heartbeats, as sent.
    pub sequence_counter: Option<u8>,
    /// The state of the first CAN controller.
    pub controller1_state: Option<ControllerState>,
    /// The state of the second CAN controller.
    pub controller2_state: Option<ControllerState>,
    /// The state of the device.
    pub equipment_status: Option<EquipmentStatus>,
}

/// PGN 126996.
#[derive(Debug, Clone, PartialEq)]
pub struct ProductInformation {
    /// The version of the NMEA 2000 database the product follows, as the number the database gives.
    pub nmea2000_version: Option<f64>,
    /// The product code given by the maker, as sent.
    pub product_code: Option<u16>,
    /// The model identifier.
    pub model_id: Option<String>,
    /// The software version.
    pub software_version: Option<String>,
    /// The model version.
    pub model_version: Option<String>,
    /// The serial code.
    pub model_serial: Option<String>,
    /// The certification level.
    pub certification_level: Option<CertificationLevel>,
    /// The load equivalency number, as sent.
    pub load_equivalency: Option<u8>,
}

/// The largest PGN number: 18 bits (Decision 4).
const PGN_LIMIT: u64 = 262_143;

pub(super) fn address_claim(message: &Message, payload: &[u8]) -> Option<AddressClaim> {
    let Message::IsoAddressClaim(m) = message else {
        return None;
    };
    let name = payload
        .get(..8)
        .and_then(|b| <[u8; 8]>::try_from(b).ok())
        .map(u64::from_le_bytes);
    let byte = |n: Option<u64>| n.and_then(|n| u8::try_from(n).ok());
    let named = |n: Option<Named>| n.map(|n| n.code);
    Some(AddressClaim {
        name,
        unique_number: m.unique_number.and_then(|n| u32::try_from(n).ok()),
        manufacturer_code: named(m.manufacturer_code).and_then(|c| u16::try_from(c).ok()),
        ecu_instance: byte(m.device_instance_lower),
        function_instance: byte(m.device_instance_upper),
        device_function: byte(named(m.device_function)),
        device_class: named(m.device_class).and_then(DeviceClass::from_code),
        system_instance: byte(m.system_instance),
        industry_group: named(m.industry_group).and_then(IndustryGroup::from_code),
        arbitrary_address_capable: match named(m.arbitrary_address_capable) {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        },
    })
}

fn pgn_number(sent: Option<u64>) -> Option<u32> {
    small(sent.filter(|n| *n <= PGN_LIMIT))
}

fn named<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

/// The typed value of a network management message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::IsoRequest(m) => Typed::IsoRequest(IsoRequest {
            pgn: pgn_number(m.pgn),
        }),
        Message::IsoAcknowledgement(m) => Typed::IsoAcknowledgement(IsoAcknowledgement {
            control: named(m.control, IsoControl::from_code),
            group_function: small(m.group_function),
            pgn: pgn_number(m.pgn),
        }),
        Message::Heartbeat(m) => Typed::Heartbeat(Heartbeat {
            data_transmit_offset: m.data_transmit_offset,
            sequence_counter: small(m.sequence_counter),
            controller1_state: named(m.controller1_state, ControllerState::from_code),
            controller2_state: named(m.controller2_state, ControllerState::from_code),
            equipment_status: named(m.equipment_status, EquipmentStatus::from_code),
        }),
        Message::ProductInformation(m) => Typed::ProductInformation(ProductInformation {
            nmea2000_version: m.nmea2000_version,
            product_code: small(m.product_code),
            model_id: non_empty(m.model_id.as_ref()),
            software_version: non_empty(m.software_version_code.as_ref()),
            model_version: non_empty(m.model_version.as_ref()),
            model_serial: non_empty(m.model_serial_code.as_ref()),
            certification_level: named(m.certification_level, CertificationLevel::from_code),
            load_equivalency: small(m.load_equivalency),
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
