//! The application data of the binary AIS messages, types 6, 8, 25 and 26 (SPEC-0070).
//!
//! Spec: `specs/0070-ais-application-messages.md`. Pure: no I/O, nothing panics, no `unwrap`. [`read`]
//! gives the content of a message whose area code and function number are known here, and `None` for
//! any other, or when the bits do not fit the message that the numbers name.
//!
//! In all the types of this module `None` in a field means that the sender has no value, or sent one
//! outside the range of the field. Values are in SI. A `code` is the number of a list, as sent;
//! reserved numbers are kept.

pub mod inland;
pub mod notices;
pub mod ports;
pub mod weather;

use geodesy::{Angle, Position};

use super::{Binary, Bits, SlotBinary};

/// How the data came: the same numbers can mean something else in the other form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Carrier {
    /// The message is for one station (type 6, or a type 25 or 26 with a destination).
    pub addressed: bool,
    /// The message is a type 25 or 26.
    pub slot: bool,
}

/// What a value with a mark says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
    /// The value itself.
    Exact,
    /// This value or more.
    OrMore,
    /// This value or less.
    OrLess,
}

/// A value that may be the end of what its sender can say.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// The value in SI.
    pub value: f64,
    /// Whether it is the value, or a limit.
    pub bound: Bound,
}

/// A time as sent. No message but one has a year, and nothing completes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Moment {
    /// Month, 1 to 12; also `None` in a message that has no month.
    pub month: Option<u8>,
    /// Day of the month, 1 to 31; also `None` in a message that has no day.
    pub day: Option<u8>,
    /// Hour, 0 to 23.
    pub hour: Option<u8>,
    /// Minute, 0 to 59.
    pub minute: Option<u8>,
}

/// How long something lasts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lasting {
    /// Not said.
    Unknown,
    /// This many seconds.
    Seconds(f64),
    /// The message cancels what an earlier one said.
    Cancelled,
}

/// Which way a value goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    /// It stays the same.
    Steady,
    /// It goes down.
    Falling,
    /// It goes up.
    Rising,
}

/// The content of a message, one variant for each kind.
#[derive(Debug, Clone, PartialEq)]
pub enum Application {
    /// Weather and water at a station (1/11 and 1/31).
    Weather(Box<weather::Weather>),
    /// Reports of sensors (1/26).
    Sensors(Vec<weather::SensorReport>),
    /// Weather seen from a ship (1/21).
    ShipWeather(Box<weather::ShipWeather>),
    /// Weather seen from a ship, with the codes of the meteorological services (1/21).
    CodedShipWeather(Box<weather::CodedShipWeather>),
    /// A notice about an area (1/22 and 1/23).
    Notice(notices::Notice),
    /// A route (1/27 and 1/28).
    Route(notices::Route),
    /// A text that belongs to another message (1/29 and 1/30).
    LinkedText(notices::LinkedText),
    /// A text (1/0).
    Text(notices::Text),
    /// A fairway is closed (1/13).
    FairwayClosed(Box<notices::FairwayClosed>),
    /// The signal for the traffic of a harbour or a channel (1/19).
    TrafficSignal(Box<notices::TrafficSignal>),
    /// Dangerous cargo and the ports with its papers (1/12).
    CargoAndPorts(Box<ports::CargoAndPorts>),
    /// Dangerous cargo (1/25).
    Cargo(ports::Cargo),
    /// When the tide lets a ship pass (1/14 and 1/32).
    TidalWindow(ports::TidalWindow),
    /// The height of a ship above its waterline, in metres (1/15).
    AirDraught(Option<Reading>),
    /// More about a ship and its voyage (1/24).
    ShipDetails(Box<ports::ShipDetails>),
    /// The number of persons on board (1/16 and 1/40).
    Persons(Option<Reading>),
    /// Targets that a traffic centre made (1/17).
    CentreTargets(Vec<ports::CentreTarget>),
    /// When a ship may enter a port (1/18).
    PortEntry(Box<ports::PortEntry>),
    /// A berth, asked for or given (1/20).
    Berth(Box<ports::Berth>),
    /// An inland ship (200/10).
    InlandShip(inland::InlandShip),
    /// A ship says when it arrives at a lock, a bridge or a terminal (200/21).
    Arrival(Box<inland::Arrival>),
    /// The answer to it (200/22).
    ArrivalAnswer(Box<inland::ArrivalAnswer>),
    /// A warning of heavy weather on inland waters (200/23).
    InlandWarning(Box<inland::InlandWarning>),
    /// Water levels of inland waters (200/24).
    InlandLevels(inland::InlandLevels),
    /// The lights of a signal of inland waters (200/40).
    InlandSignal(inland::InlandSignal),
    /// The persons on board of an inland ship (200/55).
    InlandPersons(inland::InlandPersons),
    /// The state of an aid to navigation (235/10 and 250/10).
    AidState(inland::AidState),
}

/// The content of `data`, sent with these numbers; `None` when it is not a message known here.
pub fn read(carrier: Carrier, area: u16, function: u8, data: &Bits) -> Option<Application> {
    let mut c = Cursor { bits: data, at: 0 };
    let addressed = carrier.addressed;
    match (area, function, addressed) {
        (1, 0, _) => notices::text(&mut c, carrier.slot),
        (1, 11, false) => weather::older(&mut c),
        (1, 12, true) => ports::cargo_and_ports(&mut c),
        (1, 13, false) => notices::fairway_closed(&mut c),
        (1, 14, true) => ports::older_tidal_window(&mut c),
        (1, 15, false) => ports::air_draught(&mut c),
        (1, 16, true) => ports::persons(&mut c, 35),
        (1, 16, false) | (1, 40, true) => ports::persons(&mut c, 3),
        (1, 17, false) => ports::centre_targets(&mut c),
        (1, 18, true) => ports::port_entry(&mut c),
        (1, 19, false) => notices::traffic_signal(&mut c),
        (1, 20, true) => ports::berth(&mut c),
        (1, 21, false) => weather::from_ship(&mut c),
        (1, 22, false) | (1, 23, true) => notices::notice(&mut c),
        (1, 24, false) => ports::ship_details(&mut c),
        (1, 25, true) => ports::cargo(&mut c),
        (1, 26, false) => weather::sensors(&mut c),
        (1, 27, false) | (1, 28, true) => notices::route(&mut c),
        (1, 29, false) | (1, 30, true) => notices::linked_text(&mut c),
        (1, 31, false) => weather::newer(&mut c),
        (1, 32, true) => ports::tidal_window(&mut c),
        (200, 10, false) => inland::ship(&mut c),
        (200, 21, true) => inland::arrival(&mut c),
        (200, 22, true) => inland::arrival_answer(&mut c),
        (200, 23, false) => inland::warning(&mut c),
        (200, 24, false) => inland::levels(&mut c),
        (200, 40, false) => inland::signal(&mut c),
        (200, 55, true) => inland::persons(&mut c),
        (235 | 250, 10, _) => inland::aid_state(&mut c),
        _ => None,
    }
}

impl Binary {
    /// The content of the data, when it is a message known to this module (SPEC-0070). It is read at
    /// each call.
    pub fn content(&self) -> Option<Application> {
        let carrier = Carrier {
            addressed: self.addressed.is_some(),
            slot: false,
        };
        read(carrier, self.area_code, self.function, &self.data)
    }
}

impl SlotBinary {
    /// The content of the data, when the message says what it is and it is a message known to this
    /// module (SPEC-0070). It is read at each call.
    pub fn content(&self) -> Option<Application> {
        let (area, function) = self.application?;
        let carrier = Carrier {
            addressed: self.destination.is_some(),
            slot: true,
        };
        read(carrier, area, function, &self.data)
    }
}

/// How the number of a field becomes a value: `(raw + shift) / divisor * unit + add`. The division
/// comes first, so that a decimal fraction is the nearest number to it.
#[derive(Clone, Copy)]
struct Scale {
    len: usize,
    signed: bool,
    lowest: i64,
    highest: i64,
    or_less: Option<i64>,
    or_more: Option<i64>,
    shift: i64,
    divisor: f64,
    unit: f64,
    add: f64,
}

impl Scale {
    /// An unsigned field of `len` bits whose values are `lowest` to `highest`.
    const fn new(len: usize, lowest: i64, highest: i64) -> Self {
        Self {
            len,
            signed: false,
            lowest,
            highest,
            or_less: None,
            or_more: None,
            shift: 0,
            divisor: 1.0,
            unit: 1.0,
            add: 0.0,
        }
    }

    const fn signed(mut self) -> Self {
        self.signed = true;
        self
    }

    const fn shift(mut self, shift: i64) -> Self {
        self.shift = shift;
        self
    }

    const fn per(mut self, divisor: f64) -> Self {
        self.divisor = divisor;
        self
    }

    const fn unit(mut self, unit: f64) -> Self {
        self.unit = unit;
        self
    }

    /// Degrees Celsius to kelvin.
    const fn celsius(mut self) -> Self {
        self.add = 273.15;
        self
    }

    /// The number that means the lowest value or less.
    const fn or_less(mut self, raw: i64) -> Self {
        self.or_less = Some(raw);
        self
    }

    /// The number that means the highest value or more.
    const fn or_more(mut self, raw: i64) -> Self {
        self.or_more = Some(raw);
        self
    }

    fn read(&self, raw: i64) -> Option<Reading> {
        let bound = if self.or_more == Some(raw) {
            Bound::OrMore
        } else if self.or_less == Some(raw) {
            Bound::OrLess
        } else if (self.lowest..=self.highest).contains(&raw) {
            Bound::Exact
        } else {
            return None;
        };
        let value = (raw + self.shift) as f64 / self.divisor * self.unit + self.add;
        Some(Reading { value, bound })
    }
}

/// Reads the fields one after the other. Every method gives `None` when the message must stay as
/// sent: a field is not in it, or a value shows that it is something else.
struct Cursor<'a> {
    bits: &'a Bits,
    at: usize,
}

impl Cursor<'_> {
    fn unsigned(&mut self, len: usize) -> Option<u64> {
        let value = self.bits.unsigned(self.at, len)?;
        self.at += len;
        Some(value)
    }

    fn signed(&mut self, len: usize) -> Option<i64> {
        let value = self.bits.signed(self.at, len)?;
        self.at += len;
        Some(value)
    }

    fn flag(&mut self) -> Option<bool> {
        Some(self.unsigned(1)? == 1)
    }

    /// A number of at most eight bits.
    fn byte(&mut self, len: usize) -> Option<u8> {
        u8::try_from(self.unsigned(len)?).ok()
    }

    /// A number of at most sixteen bits.
    fn word(&mut self, len: usize) -> Option<u16> {
        u16::try_from(self.unsigned(len)?).ok()
    }

    /// The number of a list, at most eight bits; `absent` stands for no value.
    fn code(&mut self, len: usize, absent: u8) -> Option<Option<u8>> {
        let code = self.byte(len)?;
        Some((code != absent).then_some(code))
    }

    fn reading(&mut self, scale: Scale) -> Option<Option<Reading>> {
        let raw = if scale.signed {
            self.signed(scale.len)?
        } else {
            i64::try_from(self.unsigned(scale.len)?).ok()?
        };
        Some(scale.read(raw))
    }

    /// As [`Cursor::reading`], for a field that has no number for a limit.
    fn value(&mut self, scale: Scale) -> Option<Option<f64>> {
        Some(self.reading(scale)?.map(|reading| reading.value))
    }

    /// A direction in degrees, in nine bits.
    fn direction(&mut self) -> Option<Option<Angle>> {
        self.angle(9, 0, 359, 1)
    }

    /// A direction in steps of `step` degrees, `lowest` to `highest` steps.
    fn angle(&mut self, len: usize, lowest: u16, highest: u16, step: u16) -> Option<Option<Angle>> {
        let raw = self.word(len)?;
        Some(
            (lowest..=highest)
                .contains(&raw)
                .then(|| Angle::from_degrees(f64::from(raw) * f64::from(step))),
        )
    }

    /// Six-bit text of `characters`, all of them in the message.
    fn text(&mut self, characters: usize) -> Option<Option<String>> {
        let len = characters * 6;
        if self.at + len > self.bits.len() {
            return None;
        }
        let text = self.bits.text(self.at, len);
        self.at += len;
        Some(text)
    }

    /// The whole characters up to the end of the message, at least one.
    fn last_text(&mut self) -> Option<String> {
        let characters = self.bits.len().saturating_sub(self.at) / 6;
        if characters == 0 {
            return None;
        }
        Some(self.text(characters)?.unwrap_or_default())
    }

    /// A coordinate in steps of `per_degree`: outside its range the message is something else, and one
    /// degree more than the most is no value.
    fn coordinate(&mut self, len: usize, per_degree: i32, most: i32) -> Option<Option<f64>> {
        let raw = self.signed(len)?;
        if raw == i64::from(per_degree) * i64::from(most + 1) {
            return Some(None);
        }
        let limit = i64::from(per_degree) * i64::from(most);
        (-limit..=limit)
            .contains(&raw)
            .then(|| Some(raw as f64 / f64::from(per_degree)))
    }

    /// Longitude and latitude in thousandths of a minute.
    fn position(&mut self) -> Option<Option<Position>> {
        let longitude = self.coordinate(25, 60_000, 180)?;
        let latitude = self.coordinate(24, 60_000, 90)?;
        Some(position(latitude, longitude))
    }

    /// Longitude and latitude in ten-thousandths of a minute.
    fn fine_position(&mut self) -> Option<Option<Position>> {
        let longitude = self.coordinate(28, 600_000, 180)?;
        let latitude = self.coordinate(27, 600_000, 90)?;
        Some(position(latitude, longitude))
    }

    /// A part of a time: `absent` is no value, and anything else outside the range shows that the
    /// message is something else.
    fn part(&mut self, len: usize, range: (u8, u8), absent: u8) -> Option<Option<u8>> {
        let part = self.byte(len)?;
        if part == absent {
            return Some(None);
        }
        (range.0..=range.1).contains(&part).then_some(Some(part))
    }

    fn month(&mut self) -> Option<Option<u8>> {
        self.part(4, (1, 12), 0)
    }

    fn day(&mut self) -> Option<Option<u8>> {
        self.part(5, (1, 31), 0)
    }

    fn hour(&mut self) -> Option<Option<u8>> {
        self.part(5, (0, 23), 24)
    }

    fn minute(&mut self) -> Option<Option<u8>> {
        self.part(6, (0, 59), 60)
    }

    /// Hour and minute.
    fn time(&mut self) -> Option<Moment> {
        let hour = self.hour()?;
        let minute = self.minute()?;
        Some(Moment {
            hour,
            minute,
            ..Moment::default()
        })
    }

    /// Day, hour and minute.
    fn day_time(&mut self) -> Option<Moment> {
        let day = self.day()?;
        let time = self.time()?;
        Some(Moment { day, ..time })
    }

    /// Month, day, hour and minute.
    fn month_day_time(&mut self) -> Option<Moment> {
        let month = self.month()?;
        let time = self.day_time()?;
        Some(Moment { month, ..time })
    }

    /// A duration in minutes; all bits set is no value.
    fn lasting(&mut self, len: usize) -> Option<Lasting> {
        let minutes = u32::try_from(self.unsigned(len)?).ok()?;
        Some(if minutes == 0 {
            Lasting::Cancelled
        } else if u64::from(minutes) == (1u64 << len) - 1 {
            Lasting::Unknown
        } else {
            Lasting::Seconds(f64::from(minutes) * 60.0)
        })
    }

    /// 0 steady, 1 falling, 2 rising, 3 no value.
    fn trend(&mut self) -> Option<Option<Trend>> {
        Some(match self.byte(2)? {
            0 => Some(Trend::Steady),
            1 => Some(Trend::Falling),
            2 => Some(Trend::Rising),
            _ => None,
        })
    }

    /// How many of the last parts of a message, each of `size` bits, are there: at least 1, at most
    /// `most`. Zeros at the end are padding.
    fn parts(&self, size: usize, most: usize) -> Option<usize> {
        let last_set = (self.at..self.bits.len())
            .rev()
            .find(|index| self.bits.bit(*index))?;
        let parts = (last_set - self.at) / size + 1;
        let fit = self.at + parts * size <= self.bits.len();
        (fit && parts <= most).then_some(parts)
    }

    /// The end of a message: `spare` bits that may be missing and are not looked at, then only zeros.
    fn end(&self, spare: usize) -> Option<()> {
        (self.at + spare..self.bits.len())
            .all(|index| !self.bits.bit(index))
            .then_some(())
    }
}

fn position(latitude: Option<f64>, longitude: Option<f64>) -> Option<Position> {
    Position::from_degrees(latitude?, longitude?).ok()
}

#[cfg(test)]
mod tests;
