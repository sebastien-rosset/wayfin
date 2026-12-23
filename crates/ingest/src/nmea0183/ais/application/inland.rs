//! Inland waterways, and the state of aids to navigation (SPEC-0070, group D).

use geodesy::{Angle, Position};

use super::{Application, Cursor, Moment, Scale};

/// A time of an inland message. Nothing says whether it is in UTC or local.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InlandTime {
    /// The year; also `None` in a message that has no year.
    pub year: Option<u16>,
    /// The rest of the time.
    pub moment: Moment,
}

/// An inland ship.
#[derive(Debug, Clone, PartialEq)]
pub struct InlandShip {
    /// Its European number.
    pub number: Option<String>,
    /// Length in metres.
    pub length: Option<f64>,
    /// Beam in metres.
    pub beam: Option<f64>,
    /// Type of the ship or the combination, a number of the ERI classification.
    pub ship_type: Option<u16>,
    /// Dangerous cargo, a code: 0 to 3 blue cones or lights, 4 the flag B.
    pub hazard: Option<u8>,
    /// Draught in metres.
    pub draught: Option<f64>,
    /// Whether it is loaded.
    pub loaded: Option<bool>,
    /// Whether its speed comes from more than a GNSS receiver.
    pub good_speed: bool,
    /// Whether its course comes from more than a GNSS receiver.
    pub good_course: bool,
    /// Whether its heading comes from more than a GNSS receiver.
    pub good_heading: bool,
}

/// An inland ship, 200/10.
pub(super) fn ship(c: &mut Cursor<'_>) -> Option<Application> {
    let ship = InlandShip {
        number: c.text(8)?,
        length: c.value(Scale::new(13, 1, 8000).per(10.0))?,
        beam: c.value(Scale::new(10, 1, 1000).per(10.0))?,
        ship_type: Some(c.word(14)?).filter(|ship_type| *ship_type != 0),
        hazard: c.code(3, 5)?,
        draught: c.value(Scale::new(11, 1, 2000).per(100.0))?,
        loaded: match c.byte(2)? {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        },
        good_speed: c.flag()?,
        good_course: c.flag()?,
        good_heading: c.flag()?,
    };
    c.end(8)?;
    Some(Application::InlandShip(ship))
}

/// A lock, a bridge or a terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlandPlace {
    /// Country, by its UN code.
    pub country: Option<String>,
    /// Place, by its UN code.
    pub location: Option<String>,
    /// Section of the fairway.
    pub section: Option<String>,
    /// Terminal.
    pub terminal: Option<String>,
    /// Hectometre of the fairway.
    pub hectometre: Option<String>,
}

fn inland_place(c: &mut Cursor<'_>) -> Option<InlandPlace> {
    Some(InlandPlace {
        country: c.text(2)?,
        location: c.text(3)?,
        section: c.text(5)?,
        terminal: c.text(5)?,
        hectometre: c.text(5)?,
    })
}

/// A time with a month and no year.
fn without_year(c: &mut Cursor<'_>) -> Option<InlandTime> {
    Some(InlandTime {
        year: None,
        moment: c.month_day_time()?,
    })
}

/// When a ship arrives at a lock, a bridge or a terminal.
#[derive(Debug, Clone, PartialEq)]
pub struct Arrival {
    /// Where.
    pub place: InlandPlace,
    /// When.
    pub time: InlandTime,
    /// How many tugs assist it, 0 to 6.
    pub tugs: Option<u8>,
    /// Height of the ship above its waterline in metres.
    pub air_draught: Option<f64>,
}

/// An arrival, 200/21.
pub(super) fn arrival(c: &mut Cursor<'_>) -> Option<Application> {
    let arrival = Arrival {
        place: inland_place(c)?,
        time: without_year(c)?,
        tugs: c.code(3, 7)?,
        air_draught: c.value(Scale::new(12, 1, 4000).per(100.0))?,
    };
    c.end(5)?;
    Some(Application::Arrival(Box::new(arrival)))
}

/// The answer to an [`Arrival`].
#[derive(Debug, Clone, PartialEq)]
pub struct ArrivalAnswer {
    /// Where.
    pub place: InlandPlace,
    /// When the ship can pass.
    pub time: InlandTime,
    /// The state of the place, a code: 0 works, 1 limited, 2 out of order.
    pub state: Option<u8>,
}

/// The answer to an arrival, 200/22.
pub(super) fn arrival_answer(c: &mut Cursor<'_>) -> Option<Application> {
    let answer = ArrivalAnswer {
        place: inland_place(c)?,
        time: without_year(c)?,
        state: c.code(2, 3)?,
    };
    c.end(2)?;
    Some(Application::ArrivalAnswer(Box::new(answer)))
}

/// A warning of heavy weather.
#[derive(Debug, Clone, PartialEq)]
pub struct InlandWarning {
    /// From when.
    pub start: InlandTime,
    /// Until when.
    pub end: InlandTime,
    /// The two ends of the area.
    pub area: [Option<Position>; 2],
    /// What it warns of, a code: 1 wind, 2 rain, 3 snow and ice, 4 thunderstorm, 5 fog, 6 low
    /// temperature, 7 high temperature, 8 flood, 9 forest fire.
    pub kind: Option<u8>,
    /// The lowest value, the 9 bits as sent: a sign and a size, of which 254 means beyond 253. The
    /// references do not agree on which sign it means, nor say what is measured.
    pub lowest_as_sent: Option<u16>,
    /// The highest value, as sent.
    pub highest_as_sent: Option<u16>,
    /// How strong, a code: 1 slight, 2 medium, 3 strong.
    pub strength: Option<u8>,
    /// Where the wind comes from, one of eight directions.
    pub wind_direction: Option<Angle>,
}

/// A warning, 200/23.
pub(super) fn warning(c: &mut Cursor<'_>) -> Option<Application> {
    let date = |c: &mut Cursor<'_>| {
        let year = c.part(8, (1, 55), 0)?;
        let month = c.month()?;
        Some((year.map(|year| 2000 + u16::from(year)), month, c.day()?))
    };
    let start_date = date(c)?;
    let end_date = date(c)?;
    let mut time = |(year, month, day)| {
        let time = c.time()?;
        Some(InlandTime {
            year,
            moment: Moment { month, day, ..time },
        })
    };
    let start = time(start_date)?;
    let end = time(end_date)?;
    let warning = InlandWarning {
        start,
        end,
        area: [c.fine_position()?, c.fine_position()?],
        kind: c.code(4, 0)?,
        lowest_as_sent: signed_size(c)?,
        highest_as_sent: signed_size(c)?,
        strength: c.code(2, 0)?,
        wind_direction: c
            .angle(4, 1, 8, 45)?
            .map(|angle| Angle::from_degrees(angle.degrees() - 45.0)),
    };
    c.end(6)?;
    Some(Application::InlandWarning(Box::new(warning)))
}

/// A sign and a size in nine bits, as sent; a size of 255 is no value with either sign.
fn signed_size(c: &mut Cursor<'_>) -> Option<Option<u16>> {
    let raw = c.word(9)?;
    Some((raw & 0xFF != 0xFF).then_some(raw))
}

/// Water levels of inland waters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlandLevels {
    /// Country, by its UN code.
    pub country: Option<String>,
    /// The gauges.
    pub gauges: Vec<Gauge>,
}

/// The water level at a gauge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gauge {
    /// The number of the gauge, 1 to 2047.
    pub number: Option<u16>,
    /// The level, the 14 bits as sent. The references do not agree on its sign, and a wrong one makes
    /// shallow water look deep.
    pub level_as_sent: Option<u16>,
}

/// Water levels, 200/24.
pub(super) fn levels(c: &mut Cursor<'_>) -> Option<Application> {
    let country = c.text(2)?;
    let gauges = (0..c.parts(25, 4)?)
        .map(|_| {
            Some(Gauge {
                number: Some(c.word(11)?).filter(|number| *number != 0),
                level_as_sent: Some(c.word(14)?).filter(|level| *level != 0),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Application::InlandLevels(InlandLevels { country, gauges }))
}

/// The lights of a signal.
#[derive(Debug, Clone, PartialEq)]
pub struct InlandSignal {
    /// Where it is.
    pub position: Option<Position>,
    /// How its lights are placed, a number of the forms of the inland standard.
    pub form: Option<u8>,
    /// Which way it faces. The reference does not say from what the angle counts.
    pub orientation: Option<Angle>,
    /// For whom it is, a code: 1 upstream, 2 downstream, 3 to the left bank, 4 to the right bank.
    pub direction: Option<u8>,
    /// Its lights by their number in the form, each a code: 0 not said, 1 no light, 2 white, 3 yellow, 4
    /// green, 5 red, 6 white flashing, 7 yellow flashing.
    pub lights: [u8; 9],
}

/// The lights of a signal, 200/40.
pub(super) fn signal(c: &mut Cursor<'_>) -> Option<Application> {
    let signal = InlandSignal {
        position: c.fine_position()?,
        form: c.code(4, 0)?.filter(|form| *form != 15),
        orientation: c.direction()?,
        direction: c.code(3, 0)?,
        lights: lights(u32::try_from(c.unsigned(30)?).ok()?)?,
    };
    c.end(11)?;
    Some(Application::InlandSignal(signal))
}

/// Nine decimal digits, the first light first.
fn lights(number: u32) -> Option<[u8; 9]> {
    let mut rest = number;
    let mut lights = [0; 9];
    for light in lights.iter_mut().rev() {
        *light = u8::try_from(rest % 10).ok()?;
        rest /= 10;
    }
    (rest == 0).then_some(lights)
}

/// The persons on board of an inland ship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InlandPersons {
    /// Crew.
    pub crew: Option<u16>,
    /// Passengers.
    pub passengers: Option<u16>,
    /// Other personnel.
    pub personnel: Option<u16>,
}

/// Persons on board, 200/55.
pub(super) fn persons(c: &mut Cursor<'_>) -> Option<Application> {
    let mut number = |len: usize, absent: u16| {
        let number = c.word(len)?;
        Some((number != absent).then_some(number))
    };
    let persons = InlandPersons {
        crew: number(8, 255)?,
        passengers: number(13, 8191)?,
        personnel: number(8, 255)?,
    };
    c.end(51)?;
    Some(Application::InlandPersons(persons))
}

/// The state of an aid to navigation, for those who look after it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AidState {
    /// Voltage of the supply of its AIS station.
    pub supply: Option<f64>,
    /// Two other voltages.
    pub other_voltages: [Option<f64>; 2],
    /// Its racon, a code: 0 none, 1 not watched, 2 works, 3 fault.
    pub racon: u8,
    /// Its light, a code: 0 none or not watched, 1 on, 2 off, 3 fault.
    pub light: u8,
    /// True when the aid has an alarm.
    pub alarm: bool,
    /// Its eight digital inputs; the lowest bit is input 0.
    pub inputs: u8,
    /// True when it is not where it should be.
    pub off_position: bool,
}

/// The state of an aid, 235/10 and 250/10.
pub(super) fn aid_state(c: &mut Cursor<'_>) -> Option<Application> {
    /// Steps of 0.05 V up to 36 V; 0 is not used.
    const VOLTAGE: Scale = Scale::new(10, 1, 720).per(20.0);
    let state = AidState {
        supply: c.value(VOLTAGE)?,
        other_voltages: [c.value(VOLTAGE)?, c.value(VOLTAGE)?],
        racon: c.byte(2)?,
        light: c.byte(2)?,
        alarm: c.flag()?,
        inputs: c.byte(8)?,
        off_position: c.flag()?,
    };
    c.end(4)?;
    Some(Application::AidState(state))
}

#[cfg(test)]
pub(super) mod tests;
