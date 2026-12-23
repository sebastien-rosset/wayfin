//! Ports and ships (SPEC-0070, group C).

use geodesy::{Angle, Position};

use super::weather::AIR_GAP;
use super::{Application, Cursor, Moment, Reading, Scale};
use crate::nmea0183::ais::Mmsi;
use crate::nmea0183::parse::KNOT;

/// Persons on board: 0 is no value, and 8191 is that many or more.
const PERSONS: Scale = Scale::new(13, 1, 8190).or_more(8191);

/// Dangerous cargo and the ports that have its papers.
#[derive(Debug, Clone, PartialEq)]
pub struct CargoAndPorts {
    /// The last port, by its UN code.
    pub last_port: Option<String>,
    /// The time of the last port, in UTC.
    pub last_time: Moment,
    /// The next port, by its UN code.
    pub next_port: Option<String>,
    /// The time of the next port, in UTC.
    pub next_time: Moment,
    /// The main dangerous good.
    pub main_good: Option<String>,
    /// Its category.
    pub category: Option<String>,
    /// Its UN number.
    pub un_number: Option<u16>,
    /// How much, in kilograms; also `None` when the unit is not said.
    pub amount: Option<f64>,
}

/// Dangerous cargo and ports, 1/12.
pub(super) fn cargo_and_ports(c: &mut Cursor<'_>) -> Option<Application> {
    let last_port = c.text(5)?;
    let last_time = c.month_day_time()?;
    let next_port = c.text(5)?;
    let next_time = c.month_day_time()?;
    let main_good = c.text(20)?;
    let category = c.text(4)?;
    let un_number = c.word(13)?;
    let amount = c.word(10)?;
    let unit = kilograms(c.byte(2)?);
    c.end(3)?;
    Some(Application::CargoAndPorts(Box::new(CargoAndPorts {
        last_port,
        last_time,
        next_port,
        next_time,
        main_good,
        category,
        un_number: (un_number != 0).then_some(un_number),
        amount: unit.map(|unit| f64::from(amount) * unit),
    })))
}

/// Kilograms in the unit of an amount of cargo.
fn kilograms(unit: u8) -> Option<f64> {
    match unit {
        1 => Some(1.0),
        2 => Some(1.0e3),
        3 => Some(1.0e6),
        _ => None,
    }
}

/// Dangerous cargo.
#[derive(Debug, Clone, PartialEq)]
pub struct Cargo {
    /// How much, in kilograms; also `None` when the unit is not said.
    pub amount: Option<f64>,
    /// What it is.
    pub items: Vec<CargoItem>,
}

/// One dangerous cargo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CargoItem {
    /// The rules that it is carried under, a code: 1 IMDG, 2 IGC, 3 BC, 4 MARPOL Annex I, 5 MARPOL
    /// Annex II, 6 regional.
    pub rules: Option<u8>,
    /// What it is under those rules, the 13 bits as sent.
    pub detail: Option<u16>,
}

/// Dangerous cargo, 1/25.
pub(super) fn cargo(c: &mut Cursor<'_>) -> Option<Application> {
    let unit = kilograms(c.byte(2)?);
    let amount = c.value(Scale::new(10, 1, 1023))?;
    let items = (0..c.parts(17, 28)?)
        .map(|_| {
            let rules = c.code(4, 0)?;
            let detail = c.word(13)?;
            Some(CargoItem {
                rules,
                detail: (detail != 0).then_some(detail),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Application::Cargo(Cargo {
        amount: amount.zip(unit).map(|(amount, unit)| amount * unit),
        items,
    }))
}

/// When the tide lets a ship pass.
#[derive(Debug, Clone, PartialEq)]
pub struct TidalWindow {
    /// The month and the day, in UTC.
    pub date: Moment,
    /// The places to pass.
    pub places: Vec<TidalPlace>,
}

/// When a ship can pass a place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TidalPlace {
    /// The place.
    pub position: Option<Position>,
    /// Hour and minute from which it can, in UTC.
    pub from: Moment,
    /// Hour and minute until which it can, in UTC.
    pub to: Moment,
    /// Where the current goes, as predicted, true.
    pub current_direction: Option<Angle>,
    /// Speed of the current, as predicted, in metres per second.
    pub current_speed: Option<Reading>,
}

/// The older layout, 1/14: latitude first, and finer.
pub(super) fn older_tidal_window(c: &mut Cursor<'_>) -> Option<Application> {
    let position = |c: &mut Cursor<'_>| {
        let latitude = c.coordinate(27, 600_000, 90)?;
        let longitude = c.coordinate(28, 600_000, 180)?;
        Some(super::position(latitude, longitude))
    };
    let speed = Scale::new(7, 0, 126).per(10.0).unit(KNOT);
    tide(c, 93, position, speed)
}

/// The newer layout, 1/32.
pub(super) fn tidal_window(c: &mut Cursor<'_>) -> Option<Application> {
    let speed = Scale::new(8, 0, 250).per(10.0).unit(KNOT).or_more(251);
    tide(c, 88, |c| c.position(), speed)
}

fn tide(
    c: &mut Cursor<'_>,
    size: usize,
    position: impl Fn(&mut Cursor<'_>) -> Option<Option<Position>>,
    speed: Scale,
) -> Option<Application> {
    let date = Moment {
        month: c.month()?,
        day: c.day()?,
        ..Moment::default()
    };
    let places = (0..c.parts(size, 3)?)
        .map(|_| {
            Some(TidalPlace {
                position: position(c)?,
                from: c.time()?,
                to: c.time()?,
                current_direction: c.direction()?,
                current_speed: c.reading(speed)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Application::TidalWindow(TidalWindow { date, places }))
}

/// The height of a ship above its waterline, 1/15.
pub(super) fn air_draught(c: &mut Cursor<'_>) -> Option<Application> {
    let draught = c.reading(Scale::new(11, 1, 2046).per(10.0).or_more(2047))?;
    c.end(5)?;
    Some(Application::AirDraught(draught))
}

/// The number of persons on board, 1/16 and 1/40, which differ in their spare bits.
pub(super) fn persons(c: &mut Cursor<'_>, spare: usize) -> Option<Application> {
    let persons = c.reading(PERSONS)?;
    c.end(spare)?;
    Some(Application::Persons(persons))
}

/// More about a ship and its voyage.
#[derive(Debug, Clone, PartialEq)]
pub struct ShipDetails {
    /// The number that links a text to this message.
    pub linkage: u16,
    /// Height of the ship above its waterline in metres.
    pub air_draught: Option<Reading>,
    /// The last port, by its UN code.
    pub last_port: Option<String>,
    /// The next port, by its UN code.
    pub next_port: Option<String>,
    /// The port after it, by its UN code.
    pub second_port: Option<String>,
    /// The state of each of [`EQUIPMENT`], a code: 0 not said, 1 works, 2 does not work, 3 no data.
    pub equipment: [u8; EQUIPMENT.len()],
    /// Ice class, a code: 0 none, 1 to 7 polar class 1 to 7, 8 Finnish-Swedish IB, 9 Finnish-Swedish
    /// IC, 10 Russian Ice1.
    pub ice_class: Option<u8>,
    /// Power of the shafts in horsepower. The message does not say which horsepower, and so it is not
    /// in watts.
    pub horsepower: Option<Reading>,
    /// Working channel on VHF.
    pub vhf_channel: Option<u16>,
    /// Type of the ship by the code of Lloyd's Register (STATCODE 5).
    pub ship_type: Option<String>,
    /// Gross tonnage.
    pub gross_tonnage: Option<Reading>,
    /// Whether the ship is laden; false when it is in ballast.
    pub laden: Option<bool>,
    /// Whether it has heavy fuel oil.
    pub heavy_fuel_oil: Option<bool>,
    /// Whether it has light fuel oil.
    pub light_fuel_oil: Option<bool>,
    /// Whether it has diesel oil.
    pub diesel_oil: Option<bool>,
    /// All of its fuel oil in kilograms.
    pub fuel: Option<Reading>,
    /// Persons on board.
    pub persons: Option<Reading>,
}

/// The equipment whose state [`ShipDetails`] gives, in the order of the message.
pub const EQUIPMENT: [&str; 25] = [
    "AIS class A",
    "automatic tracking aid",
    "bridge watch alarm",
    "ECDIS backup",
    "paper chart",
    "echo sounder",
    "electronic plotting aid",
    "emergency steering gear",
    "GNSS",
    "gyro compass",
    "LRIT",
    "magnetic compass",
    "NAVTEX",
    "radar (ARPA)",
    "radar (S band)",
    "radar (X band)",
    "HF radio",
    "Inmarsat radio",
    "MF radio",
    "VHF radio",
    "speed log over ground",
    "speed log through water",
    "transmitting heading device",
    "track control system",
    "voyage data recorder",
];

/// More about a ship, 1/24.
pub(super) fn ship_details(c: &mut Cursor<'_>) -> Option<Application> {
    /// 262142 is that much or more, and 262143 no value.
    const EIGHTEEN: Scale = Scale::new(18, 0, 262_141).or_more(262_142);
    let details = ShipDetails {
        linkage: c.word(10)?,
        air_draught: c.reading(AIR_GAP)?,
        last_port: c.text(5)?,
        next_port: c.text(5)?,
        second_port: c.text(5)?,
        equipment: {
            let states = codes(c)?;
            // A reserved state.
            c.byte(2)?;
            states
        },
        ice_class: c.code(4, 15)?,
        horsepower: c.reading(EIGHTEEN)?,
        vhf_channel: Some(c.word(12)?).filter(|channel| *channel != 0),
        ship_type: c.text(7)?,
        gross_tonnage: c.reading(EIGHTEEN)?,
        laden: match c.byte(2)? {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        },
        heavy_fuel_oil: no_yes(c)?,
        light_fuel_oil: no_yes(c)?,
        diesel_oil: no_yes(c)?,
        fuel: c.reading(Scale::new(14, 0, 16_381).unit(1000.0).or_more(16_382))?,
        persons: c.reading(PERSONS)?,
    };
    c.end(10)?;
    Some(Application::ShipDetails(Box::new(details)))
}

/// Codes of two bits, one after the other.
fn codes<const N: usize>(c: &mut Cursor<'_>) -> Option<[u8; N]> {
    let mut codes = [0; N];
    for code in &mut codes {
        *code = c.byte(2)?;
    }
    Some(codes)
}

/// 1 no, 2 yes.
fn no_yes(c: &mut Cursor<'_>) -> Option<Option<bool>> {
    Some(match c.byte(2)? {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    })
}

/// A target that a traffic centre made, for example of a ship that its radar sees.
#[derive(Debug, Clone, PartialEq)]
pub struct CentreTarget {
    /// Who it is.
    pub identity: Identity,
    /// Where it is.
    pub position: Option<Position>,
    /// Course over ground, true.
    pub course: Option<Angle>,
    /// Second of the minute in UTC, 0 to 59.
    pub second: Option<u8>,
    /// Speed over ground in metres per second.
    pub speed: Option<f64>,
}

/// Who a [`CentreTarget`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identity {
    /// By its MMSI.
    Mmsi(Mmsi),
    /// By its IMO number.
    Imo(u32),
    /// By its call sign.
    CallSign(Option<String>),
    /// By another name; `None` when nobody knows.
    Other(Option<String>),
}

/// Targets of a traffic centre, 1/17.
pub(super) fn centre_targets(c: &mut Cursor<'_>) -> Option<Application> {
    (0..c.parts(120, 4)?)
        .map(|_| {
            let identity = identity(c)?;
            c.byte(4)?;
            let latitude = c.coordinate(24, 60_000, 90)?;
            let longitude = c.coordinate(25, 60_000, 180)?;
            Some(CentreTarget {
                identity,
                position: super::position(latitude, longitude),
                course: c.direction()?,
                second: Some(c.byte(6)?).filter(|second| *second < 60),
                speed: c.value(Scale::new(8, 0, 254).unit(KNOT))?,
            })
        })
        .collect::<Option<Vec<_>>>()
        .map(Application::CentreTargets)
}

/// The kind of an identity in 2 bits, then a number or 7 characters in 42 bits. A number that has more
/// than nine digits, or seven for the IMO, shows that the message is something else.
fn identity(c: &mut Cursor<'_>) -> Option<Identity> {
    let number = |c: &mut Cursor<'_>, most: u32| {
        let number = u32::try_from(c.unsigned(42)?).ok()?;
        (number <= most).then_some(number)
    };
    Some(match c.byte(2)? {
        0 => Identity::Mmsi(Mmsi(number(c, 999_999_999)?)),
        1 => Identity::Imo(number(c, 9_999_999)?),
        2 => Identity::CallSign(c.text(7)?),
        _ => Identity::Other(c.text(7)?),
    })
}

/// When a ship may enter a port.
#[derive(Debug, Clone, PartialEq)]
pub struct PortEntry {
    /// The number that links a text to this message.
    pub linkage: u16,
    /// The time, in UTC.
    pub time: Moment,
    /// The name of the port and the berth.
    pub berth: Option<String>,
    /// The destination, by its UN code.
    pub destination: Option<String>,
    /// Where it is.
    pub position: Option<Position>,
}

/// The time to enter a port, 1/18.
pub(super) fn port_entry(c: &mut Cursor<'_>) -> Option<Application> {
    let entry = PortEntry {
        linkage: c.word(10)?,
        time: c.month_day_time()?,
        berth: c.text(20)?,
        destination: c.text(5)?,
        position: c.position()?,
    };
    c.end(43)?;
    Some(Application::PortEntry(Box::new(entry)))
}

/// A berth: asked for when a ship sends it, given when an authority does.
#[derive(Debug, Clone, PartialEq)]
pub struct Berth {
    /// The number that links a text to this message.
    pub linkage: u16,
    /// Length of the berth in metres.
    pub length: Option<Reading>,
    /// Depth of the water at the berth in metres.
    pub depth: Option<Reading>,
    /// How to moor, a code: 1 port side to, 2 starboard side to, 3 end on, 4 mooring buoy, 5
    /// anchorage.
    pub mooring: Option<u8>,
    /// The time asked for or given, in UTC.
    pub time: Moment,
    /// Each of [`SERVICES`], a code: 0 not available or asked, 1 available, 2 unknown. `None` when the
    /// message says that they are not known.
    pub services: Option<[u8; SERVICES.len()]>,
    /// The name of the berth.
    pub name: Option<String>,
    /// The centre of the berth.
    pub position: Option<Position>,
}

/// The services at a [`Berth`], in the order of the message.
pub const SERVICES: [&str; 26] = [
    "agent",
    "fuel",
    "chandler",
    "stevedore",
    "electricity",
    "drinking water",
    "customs",
    "cartage",
    "cranes",
    "lifts",
    "medical facilities",
    "navigation repair",
    "provisions",
    "ship repair",
    "surveyor",
    "steam",
    "tugs",
    "solid waste disposal",
    "liquid waste disposal",
    "hazardous waste disposal",
    "ballast exchange",
    "additional services",
    "regional 1",
    "regional 2",
    "reserved 1",
    "reserved 2",
];

/// A berth, 1/20.
pub(super) fn berth(c: &mut Cursor<'_>) -> Option<Application> {
    let berth = Berth {
        linkage: c.word(10)?,
        length: c.reading(Scale::new(9, 1, 510).or_more(511))?,
        depth: c.reading(Scale::new(8, 1, 254).per(10.0).or_more(255))?,
        mooring: c.code(3, 0)?,
        time: c.month_day_time()?,
        services: {
            let known = c.flag()?;
            let services = codes(c)?;
            known.then_some(services)
        },
        name: c.text(20)?,
        position: c.position()?,
    };
    c.end(0)?;
    Some(Application::Berth(Box::new(berth)))
}

#[cfg(test)]
pub(super) mod tests;
