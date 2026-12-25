//! A DSC call as the alerts read it (SPEC-0109).

use engine_api::{Call, CallCategory, CallFormat, DistressNature, Expansion, Position};
use navcore::dsc_calls::CallNews;

use crate::nmea0183::dsc::{
    CallEvent, Category, Dsc, Format, Nature, PositionFix, Telecommand, TimeFix, address_mmsi,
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
        category: dsc.category().map(|category| match category {
            Category::Routine => CallCategory::Routine,
            Category::Safety => CallCategory::Safety,
            Category::Urgency => CallCategory::Urgency,
            Category::Distress => CallCategory::Distress,
            Category::Other(_) => CallCategory::Other,
        }),
        nature: dsc.nature_of_distress().map(|nature| match nature {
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
        }),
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
    }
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
                Some(CallNews::Expanded(call(&dsc, known(fix), Expansion::Added)))
            }
            CallEvent::ExpansionMissing { call: dsc } => {
                let position = known(dsc.position());
                Some(CallNews::Missing(call(&dsc, position, Expansion::Missing)))
            }
            CallEvent::Unmatched(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests;
