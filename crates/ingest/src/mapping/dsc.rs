//! A DSC call as the alerts read it (SPEC-0109).

use engine_api::CallNews;
use engine_api::{Call, CallCategory, CallFormat, DistressNature, Expansion, OtherDatum, Position};

use crate::n2k::Message;
use crate::n2k::typed::messages::{self, Named};
use crate::nmea0183::dsc::{
    CallEvent, Category, DataSet, Datum, Dsc, Dse, ExpansionValue, Format, Nature, PositionFix,
    Telecommand, TimeFix, address_mmsi,
};

fn mmsi(text: Option<&str>) -> Option<u32> {
    address_mmsi(text?)?.parse().ok()
}

fn known(fix: Option<PositionFix>) -> Option<Position> {
    match fix? {
        PositionFix::Known(position) => Some(position),
        PositionFix::NotAvailable => None,
    }
}

fn category(category: Category) -> CallCategory {
    match category {
        Category::Routine => CallCategory::Routine,
        Category::Safety => CallCategory::Safety,
        Category::Urgency => CallCategory::Urgency,
        Category::Distress => CallCategory::Distress,
        Category::Other(_) => CallCategory::Other,
    }
}

fn nature(nature: Nature) -> DistressNature {
    match nature {
        Nature::FireOrExplosion => DistressNature::FireOrExplosion,
        Nature::Flooding => DistressNature::Flooding,
        Nature::Collision => DistressNature::Collision,
        Nature::Grounding => DistressNature::Grounding,
        Nature::Listing => DistressNature::Listing,
        Nature::Sinking => DistressNature::Sinking,
        Nature::DisabledAdrift => DistressNature::DisabledAdrift,
        Nature::Undesignated => DistressNature::Undesignated,
        Nature::AbandoningShip => DistressNature::AbandoningShip,
        Nature::Piracy => DistressNature::Piracy,
        Nature::ManOverboard => DistressNature::ManOverboard,
        Nature::Other(_) => DistressNature::Other,
    }
}

fn call(dsc: &Dsc, position: Option<Position>, expansion: Expansion) -> Call {
    let format = match dsc.format() {
        Some(Format::Distress) => CallFormat::Distress,
        Some(Format::AllShips) => CallFormat::AllShips,
        Some(Format::Individual | Format::IndividualAutomatic) => CallFormat::Individual,
        Some(Format::Group) => CallFormat::Group,
        Some(Format::Area) => CallFormat::Area,
        Some(Format::Other(_)) | None => CallFormat::Other,
    };
    let relay = dsc.telecommand() == Some(Telecommand::DistressRelay);
    let acknowledgement = dsc.is_distress_acknowledgement();
    let caller = mmsi(dsc.address.as_deref());
    let named = mmsi(dsc.distress_mmsi.as_deref());
    // A distress alert is the caller's own unless it names another.
    let in_distress = named.or(caller.filter(|_| format == CallFormat::Distress));
    // The vessel in distress takes it back: its own alert naming itself, or its own acknowledgement.
    let cancelled = dsc.is_self_cancel() || (acknowledgement && named.is_some() && named == caller);
    Call {
        format,
        category: dsc.category().map(category),
        nature: dsc.nature_of_distress().map(nature),
        caller,
        in_distress,
        position,
        time: match dsc.time() {
            Some(TimeFix::Known(time)) => Some((time.hour, time.minute)),
            Some(TimeFix::NotAvailable) | None => None,
        },
        relay,
        acknowledgement,
        cancelled,
        expansion,
        datum: None,
    }
}

/// The datum that an expansion names, if it is not WGS 84.
fn other_datum(expansions: &[Dse]) -> Option<OtherDatum> {
    named_datum(expansions.iter().flat_map(|dse| dse.sets.iter().cloned()))
}

fn named_datum(mut sets: impl Iterator<Item = DataSet>) -> Option<OtherDatum> {
    sets.find_map(|set| match set.value()? {
        ExpansionValue::PositionSource { datum, .. } => match datum {
            Datum::Wgs84 => None,
            Datum::Wgs72 => Some(OtherDatum::Wgs72),
            Datum::Other | Datum::Code(_) => Some(OtherDatum::Other),
        },
        ExpansionValue::Speed(_) | ExpansionValue::PersonsOnBoard(_) => None,
    })
}

/// What the alerts are told of what a connection's assembler gave.
pub fn news(events: Vec<CallEvent>) -> Vec<CallNews> {
    events
        .into_iter()
        .filter_map(|event| match event {
            CallEvent::Received {
                call: dsc,
                expansion_expected,
            } => {
                let expansion = if expansion_expected {
                    Expansion::Waiting
                } else {
                    Expansion::None
                };
                let position = known(dsc.position());
                Some(CallNews::Received(call(&dsc, position, expansion)))
            }
            CallEvent::Expanded {
                call: dsc,
                expansions,
            } => {
                let fix = expansions
                    .iter()
                    .find(|dse| dse.enhanced_position().is_some())
                    .map_or_else(|| dsc.position(), |dse| dsc.position_with(dse));
                let mut expanded = call(&dsc, known(fix), Expansion::Added);
                expanded.datum = other_datum(&expansions);
                Some(CallNews::Expanded(expanded))
            }
            CallEvent::ExpansionMissing { call: dsc } => {
                let position = known(dsc.position());
                Some(CallNews::Missing(call(&dsc, position, Expansion::Missing)))
            }
            CallEvent::Unmatched(_) => None,
        })
        .collect()
}

/// What PGN 129808 says of a call a radio received (SPEC-0164). The codes are those of the
/// sentences plus 100, and the MMSIs are followed by a 0 as theirs are.
pub fn said_n2k(message: &Message) -> Option<CallNews> {
    let decoded = messages::decode(message.pgn, &message.data)?;
    let datum = datum_of(&decoded);
    let fields = match &decoded {
        messages::Message::DscDistressCallInformation(m) => Bus {
            // The format says which message it is.
            format: Some(Named {
                code: 112,
                name: None,
            }),
            category: m.dsc_category,
            address: m.dsc_message_address,
            nature: m.nature_of_distress,
            telecommand: None,
            latitude: m.latitude_of_vessel_reported,
            longitude: m.longitude_of_vessel_reported,
            time: m.time_of_position,
            named: m.mmsi_of_ship_in_distress,
        },
        messages::Message::DscDistressAcknowledgementOrRelay(m) => Bus {
            format: m.dsc_format_symbol,
            // This form is of the distress category.
            category: Some(Named {
                code: 112,
                name: None,
            }),
            address: m.dsc_message_address,
            nature: m.nature_of_distress,
            telecommand: m.field_1st_telecommand,
            latitude: m.latitude_of_vessel_reported,
            longitude: m.longitude_of_vessel_reported,
            time: m.time_of_position,
            named: m.mmsi_of_ship_in_distress,
        },
        messages::Message::DscCallInformation(m) => Bus {
            format: m.dsc_format_symbol,
            category: m.dsc_category_symbol,
            address: m.dsc_message_address,
            nature: None,
            telecommand: m.field_1st_telecommand,
            latitude: m.latitude_of_vessel_reported,
            longitude: m.longitude_of_vessel_reported,
            time: m.time_of_position,
            named: m.mmsi_of_ship_in_distress,
        },
        _ => return None,
    };
    bus_call(&fields).map(|call| CallNews::Received(Call { datum, ..call }))
}

/// The datum that the expansion fields of the message name, if it is not WGS 84. Their codes are
/// those of `DSE` plus 100, and their data is written as `DSE` writes it.
fn datum_of(message: &messages::Message) -> Option<OtherDatum> {
    let sets: Vec<(Option<Named>, Option<&String>)> = match message {
        messages::Message::DscDistressCallInformation(m) => m
            .items
            .iter()
            .map(|i| {
                (
                    i.dsc_expansion_field_symbol,
                    i.dsc_expansion_field_data.as_ref(),
                )
            })
            .collect(),
        messages::Message::DscDistressAcknowledgementOrRelay(m) => m
            .items
            .iter()
            .map(|i| {
                (
                    i.dsc_expansion_field_symbol,
                    i.dsc_expansion_field_data.as_ref(),
                )
            })
            .collect(),
        messages::Message::DscCallInformation(m) => m
            .items
            .iter()
            .map(|i| {
                (
                    i.dsc_expansion_field_symbol,
                    i.dsc_expansion_field_data.as_ref(),
                )
            })
            .collect(),
        _ => Vec::new(),
    };
    named_datum(sets.into_iter().filter_map(|(symbol, data)| {
        Some(DataSet {
            code: Some(bus_code(symbol)?),
            data: Some(data?.clone()),
        })
    }))
}

/// The fields of the three forms of the message.
struct Bus {
    format: Option<Named>,
    category: Option<Named>,
    address: Option<u64>,
    nature: Option<Named>,
    telecommand: Option<Named>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    time: Option<f64>,
    named: Option<u64>,
}

fn bus_code(named: Option<Named>) -> Option<u8> {
    u8::try_from(named?.code.checked_sub(100)?).ok()
}

/// The MMSI in a field of ten digits that ends in 0; 0 is no station.
fn bus_mmsi(field: Option<u64>) -> Option<u32> {
    let field = field.filter(|field| field % 10 == 0 && *field > 0)?;
    u32::try_from(field / 10)
        .ok()
        .filter(|mmsi| *mmsi <= 999_999_999)
}

fn bus_call(bus: &Bus) -> Option<Call> {
    let format = match Format::from_code(bus_code(bus.format)?) {
        Format::Distress => CallFormat::Distress,
        Format::AllShips => CallFormat::AllShips,
        Format::Individual | Format::IndividualAutomatic => CallFormat::Individual,
        Format::Group => CallFormat::Group,
        Format::Area => CallFormat::Area,
        Format::Other(_) => CallFormat::Other,
    };
    let telecommand = bus_code(bus.telecommand).map(Telecommand::from_code);
    let relay = telecommand == Some(Telecommand::DistressRelay);
    let acknowledgement = telecommand == Some(Telecommand::DistressAcknowledgement);
    let caller = bus_mmsi(bus.address);
    let named = bus_mmsi(bus.named);
    let position = match (bus.latitude, bus.longitude) {
        (Some(latitude), Some(longitude)) => {
            Position::from_degrees(latitude.to_degrees(), longitude.to_degrees()).ok()
        }
        _ => None,
    };
    let time = bus.time.and_then(|seconds| {
        let minutes = (seconds / 60.0) as u32;
        let hour = u8::try_from(minutes / 60).ok().filter(|hour| *hour < 24)?;
        Some((hour, u8::try_from(minutes % 60).ok()?))
    });
    Some(Call {
        format,
        category: bus_code(bus.category).map(|code| category(Category::from_code(code))),
        nature: bus_code(bus.nature).map(|code| nature(Nature::from_code(code))),
        caller,
        in_distress: named.or(caller.filter(|_| format == CallFormat::Distress)),
        position,
        time,
        relay,
        acknowledgement,
        // Only the vessel's own acknowledgement takes a distress back here: an alert that names its
        // sender may be an ordinary one on the bus, and must not end as cancelled.
        cancelled: acknowledgement && named.is_some() && named == caller,
        expansion: Expansion::None,
        datum: None,
    })
}

#[cfg(test)]
mod tests;
