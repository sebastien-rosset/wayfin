//! A received DSC call as `DSC` and `DSE` sentences or PGN 129808.

use engine_api::{Call, CallCategory, CallFormat, DistressNature, OtherDatum};
use geodesy::Position;

use super::super::{Outgoing, OutputMessage, Protocol, Sentence};
use crate::n2k::pgn::{self, FieldValue, Value, definitions, encode};
use crate::nmea0183::checksum;
use crate::nmea0183::parse::Talker;

const DISTRESS_FORMAT: u8 = 12;
const ACKNOWLEDGEMENT: u8 = 10;
const RELAY: u8 = 12;

/// The codes of a call, those of NMEA 0183; NMEA 2000 adds 100 to each.
struct Codes {
    format: u8,
    category: Option<u8>,
    nature: Option<u8>,
    telecommand: Option<u8>,
    /// The vessel in distress, where the call names it apart from its sender.
    named: Option<u32>,
}

/// The codes, or nothing for a call of a format that is not known: it would read as something else.
fn codes(call: &Call) -> Option<Codes> {
    let telecommand = if call.acknowledgement {
        Some(ACKNOWLEDGEMENT)
    } else if call.relay {
        Some(RELAY)
    } else {
        None
    };
    let format = match call.format {
        CallFormat::Distress => DISTRESS_FORMAT,
        CallFormat::AllShips => 16,
        CallFormat::Individual => 20,
        CallFormat::Group => 14,
        CallFormat::Area => 2,
        CallFormat::Other => return None,
    };
    let own_alert = format == DISTRESS_FORMAT;
    // A distress alert names the vessel apart only to cancel.
    let named = if own_alert {
        call.cancelled.then_some(call.caller).flatten()
    } else {
        call.in_distress
    };
    Some(Codes {
        format,
        category: call.category.and_then(|category| match category {
            CallCategory::Routine => Some(0),
            CallCategory::Safety => Some(8),
            CallCategory::Urgency => Some(10),
            CallCategory::Distress => Some(12),
            CallCategory::Other => None,
        }),
        nature: call.nature.and_then(|nature| {
            Some(match nature {
                DistressNature::FireOrExplosion => 0,
                DistressNature::Flooding => 1,
                DistressNature::Collision => 2,
                DistressNature::Grounding => 3,
                DistressNature::Listing => 4,
                DistressNature::Sinking => 5,
                DistressNature::DisabledAdrift => 6,
                DistressNature::Undesignated => 7,
                DistressNature::AbandoningShip => 8,
                DistressNature::Piracy => 9,
                DistressNature::ManOverboard => 10,
                DistressNature::Other => return None,
            })
        }),
        telecommand: if own_alert { None } else { telecommand },
        named,
    })
}

pub(super) fn write(
    protocol: Protocol,
    talker: Talker,
    call: &Call,
    expanded: bool,
) -> Vec<Outgoing> {
    let Some(codes) = codes(call) else {
        return Vec::new();
    };
    // A distress alert taken back would read as a new one on the bus: it is not sent there.
    if protocol == Protocol::Nmea2000 && call.cancelled && codes.format == DISTRESS_FORMAT {
        return Vec::new();
    }
    match protocol {
        Protocol::Nmea0183 => sentences(talker, call, &codes, expanded),
        Protocol::Nmea2000 => message(call, &codes)
            .map(Outgoing::from)
            .into_iter()
            .collect(),
    }
}

/// Degrees as whole degrees, whole minutes and ten-thousandths of a minute, all cut off as DSC does.
fn split(degrees: f64) -> (u64, u64, u64) {
    // Ten-thousandths of a minute; the half step keeps a value from falling under its own minute.
    let units = (degrees.abs() * 600_000.0).round() as u64;
    (units / 600_000, units / 10_000 % 60, units % 10_000)
}

/// The quadrant, `ddmm` and `dddmm`.
fn position_field(position: Position) -> String {
    let (lat, lon) = (position.latitude_degrees(), position.longitude_degrees());
    let quadrant = u8::from(lon < 0.0) + 2 * u8::from(lat < 0.0);
    let (lat_degrees, lat_minutes, _) = split(lat);
    let (lon_degrees, lon_minutes, _) = split(lon);
    format!("{quadrant}{lat_degrees:02}{lat_minutes:02}{lon_degrees:03}{lon_minutes:02}")
}

fn address(mmsi: Option<u32>) -> String {
    mmsi.map_or_else(String::new, |mmsi| format!("{mmsi:09}0"))
}

fn two(code: Option<u8>) -> String {
    code.map_or_else(String::new, |code| format!("{code:02}"))
}

fn sentence(talker: Talker, formatter: &str, fields: &[String]) -> Outgoing {
    let body = format!("{}{formatter},{}", talker.as_str(), fields.join(","));
    Outgoing::from(Sentence(format!("${body}*{:02X}", checksum(&body))))
}

fn sentences(talker: Talker, call: &Call, codes: &Codes, expanded: bool) -> Vec<Outgoing> {
    // Fields 5 and 6 are a position and a time in a distress alert; in other calls they are read as
    // a frequency and a telephone number.
    let carries_position = codes.format == DISTRESS_FORMAT;
    let call_position = call.position.filter(|_| carries_position);
    let position = match call_position {
        Some(position) => position_field(position),
        None if carries_position => "9999999999".to_owned(),
        None => String::new(),
    };
    let time = match call.time.filter(|_| carries_position) {
        Some((hour, minute)) => format!("{hour:02}{minute:02}"),
        None if carries_position => "8888".to_owned(),
        None => String::new(),
    };
    // Field 3 of a distress alert is its nature; of any other call, what it asks for.
    let own_alert = codes.format == DISTRESS_FORMAT;
    let first = if own_alert {
        codes.nature
    } else {
        codes.telecommand
    };
    // The expansion holds the finer position and the datum, where it is not WGS 84.
    let datum = call.datum.filter(|_| call_position.is_some());
    let refined = expanded && call_position.is_some();
    let fields = [
        two(Some(codes.format)),
        address(call.caller),
        two(codes.category),
        two(first),
        String::new(),
        position,
        time,
        address(codes.named),
        two(codes.nature.filter(|_| !own_alert)),
        "S".to_owned(),
        if refined || datum.is_some() {
            "E".to_owned()
        } else {
            String::new()
        },
    ];
    let mut out = vec![sentence(talker, "DSC", &fields)];
    let mut sets = Vec::new();
    if let Some(position) = call_position.filter(|_| refined) {
        let (_, _, lat) = split(position.latitude_degrees());
        let (_, _, lon) = split(position.longitude_degrees());
        sets.push("00".to_owned());
        sets.push(format!("{lat:04}{lon:04}"));
    }
    if let Some(datum) = datum {
        sets.push("01".to_owned());
        sets.push(datum_data(datum).to_owned());
    }
    if !sets.is_empty() {
        let mut fields = vec![
            "1".to_owned(),
            "1".to_owned(),
            "A".to_owned(),
            address(call.caller),
        ];
        fields.append(&mut sets);
        out.push(sentence(talker, "DSE", &fields));
    }
    out
}

/// The expansion data that names a datum. The position's source is not kept, so "another source",
/// with no dilution of precision.
fn datum_data(datum: OtherDatum) -> &'static str {
    match datum {
        OtherDatum::Wgs72 => "080001",
        OtherDatum::Other => "080002",
    }
}

fn message(call: &Call, codes: &Codes) -> Option<OutputMessage> {
    let distress_alert = codes.format == DISTRESS_FORMAT;
    let about_distress = codes.category == Some(12);
    let id = if distress_alert {
        "dscDistressCallInformation"
    } else if about_distress {
        "dscDistressAcknowledgementOrRelay"
    } else {
        "dscCallInformation"
    };
    let (format_id, category_id) = if distress_alert {
        ("dscFormat", "dscCategory")
    } else {
        ("dscFormatSymbol", "dscCategorySymbol")
    };
    let mut values: Vec<FieldValue<'_>> = Vec::new();
    let mut set = |id: &'static str, value: Value<'static>| {
        values.push(FieldValue {
            id,
            repetition: 0,
            inner: 0,
            value,
        });
    };
    let code = |code: u8| Value::Code(u64::from(code) + 100);
    set(format_id, code(codes.format));
    if let Some(category) = codes.category {
        set(category_id, code(category));
    }
    if let Some(caller) = call.caller {
        set("dscMessageAddress", Value::Code(u64::from(caller) * 10));
    }
    if let Some(nature) = codes.nature {
        set("natureOfDistress", code(nature));
    }
    if let Some(telecommand) = codes.telecommand {
        set("1stTelecommand", code(telecommand));
    }
    if let Some(position) = call.position {
        set(
            "latitudeOfVesselReported",
            Value::Number(position.latitude_degrees().to_radians()),
        );
        set(
            "longitudeOfVesselReported",
            Value::Number(position.longitude_degrees().to_radians()),
        );
    }
    if let Some((hour, minute)) = call.time {
        let seconds = u32::from(hour) * 3600 + u32::from(minute) * 60;
        set("timeOfPosition", Value::Number(f64::from(seconds)));
    }
    if let Some(datum) = call.datum.filter(|_| call.position.is_some()) {
        set("expansionEnabled", Value::Code(1));
        set("dscExpansionFieldSymbol", Value::Code(101));
        set(
            "dscExpansionFieldData",
            Value::Text(datum_data(datum).to_owned()),
        );
    }
    // The message cannot be without this field: 0, which is no MMSI, says there is none.
    set(
        "mmsiOfShipInDistress",
        Value::Code(codes.named.map_or(0, |named| u64::from(named) * 10)),
    );
    let definition = definitions(129_808).iter().find(|d| d.id == id)?;
    let data = encode(definition, &values).ok()?;
    let priority = pgn::lookup(129_808).first().and_then(|row| row.priority)?;
    Some(OutputMessage {
        pgn: 129_808,
        priority,
        data,
    })
}
