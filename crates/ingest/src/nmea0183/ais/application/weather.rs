//! Weather and water: stations ashore, sensors and ships (SPEC-0070, group A).

use geodesy::{Angle, Position};

use super::super::Bits;
use super::{Application, Bound, Cursor, Lasting, Moment, Reading, Scale, Trend};
use crate::nmea0183::parse::KNOT;

/// Metres in a nautical mile.
const MILE: f64 = 1852.0;

/// Hectopascals above 799, 0 being 799 or less and 402 being 1201 or more.
const PRESSURE: Scale = Scale::new(9, 1, 401)
    .shift(799)
    .unit(100.0)
    .or_less(0)
    .or_more(402);
/// Tenths per mille. The reference says per cent, which would be ten times the salt of the sea.
const SALINITY: Scale = Scale::new(9, 0, 500).per(10.0).unit(0.001);
/// Per cent.
const HUMIDITY: Scale = Scale::new(7, 0, 100).per(100.0);
/// Seconds.
const PERIOD: Scale = Scale::new(6, 0, 60);
/// Tenths of a metre, 25.1 or more being 251.
const WAVE_HEIGHT: Scale = Scale::new(8, 0, 250).per(10.0).or_more(251);
/// Tenths of a knot, 25.1 or more being 251.
const CURRENT_SPEED: Scale = Scale::new(8, 0, 250).per(10.0).unit(KNOT).or_more(251);
/// Whole metres below the surface.
const CURRENT_DEPTH: Scale = Scale::new(5, 0, 30);
/// Whole knots.
const WIND_SPEED: Scale = Scale::new(7, 0, 126).unit(KNOT);
/// Tenths of a degree Celsius, signed.
const AIR_TEMPERATURE: Scale = Scale::new(11, -600, 600).signed().per(10.0).celsius();
const DEW_POINT: Scale = Scale::new(10, -200, 500).signed().per(10.0).celsius();
/// Tenths of a degree Celsius from -10.
const WATER_TEMPERATURE: Scale = Scale::new(10, 0, 600).shift(-100).per(10.0).celsius();

/// The wind at one time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wind {
    /// Mean speed over ten minutes, in metres per second.
    pub speed: Option<Reading>,
    /// Highest speed in ten minutes, in metres per second.
    pub gust: Option<Reading>,
    /// Where it comes from, true.
    pub direction: Option<Angle>,
    /// Where the gust comes from, true.
    pub gust_direction: Option<Angle>,
}

/// A current at one depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Current {
    /// Depth in metres; 0 for the current at the surface.
    pub depth: Option<Reading>,
    /// Speed in metres per second.
    pub speed: Option<Reading>,
    /// Where it goes, true.
    pub direction: Option<Angle>,
}

/// Waves of one kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Waves {
    /// Height in metres.
    pub height: Option<Reading>,
    /// Period in seconds.
    pub period: Option<f64>,
    /// Where they come from, true.
    pub direction: Option<Angle>,
}

/// Weather and water at a station.
#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    /// Where the station is.
    pub position: Option<Position>,
    /// Whether the position is good to 10 m; `None` in the older layout, which does not say.
    pub accurate: Option<bool>,
    /// Day, hour and minute in UTC.
    pub time: Moment,
    /// The wind.
    pub wind: Wind,
    /// Temperature of the air in kelvin.
    pub air_temperature: Option<f64>,
    /// Relative humidity, 0 to 1.
    pub humidity: Option<f64>,
    /// Dew point in kelvin.
    pub dew_point: Option<f64>,
    /// Pressure of the air in pascals.
    pub pressure: Option<Reading>,
    /// Which way the pressure goes.
    pub pressure_trend: Option<Trend>,
    /// Visibility in metres.
    pub visibility: Option<Reading>,
    /// Water level above the local chart datum in metres, the tide included.
    pub water_level: Option<f64>,
    /// Which way the water level goes.
    pub water_level_trend: Option<Trend>,
    /// The current at the surface and at two depths.
    pub currents: [Current; 3],
    /// Waves made by the wind here.
    pub waves: Waves,
    /// Swell.
    pub swell: Waves,
    /// Sea state, a number of the Beaufort scale.
    pub sea_state: Option<u8>,
    /// Temperature of the water in kelvin.
    pub water_temperature: Option<f64>,
    /// Kind of precipitation, a code: 1 rain, 2 thunderstorm, 3 freezing rain, 4 mixed or ice, 5 snow.
    pub precipitation: Option<u8>,
    /// Salinity, kilograms of salt in a kilogram of water.
    pub salinity: Option<Reading>,
    /// Ice, a code: 0 no, 1 yes.
    pub ice: Option<u8>,
}

/// What the older and the newer layout of [`Weather`] do in their own way.
struct Layout {
    wind_speed: Scale,
    air_temperature: Scale,
    dew_point: Scale,
    pressure: Scale,
    water_level: Scale,
    current_speed: Scale,
    wave_height: Scale,
    water_temperature: Scale,
    salinity: Scale,
    /// All bits set in a signed temperature is no value.
    all_set_is_absent: bool,
    /// The visibility has a bit that says that the instrument could not see further.
    visibility_flag: bool,
}

const OLDER: Layout = Layout {
    wind_speed: WIND_SPEED,
    air_temperature: Scale::new(11, 0, 1200).shift(-600).per(10.0).celsius(),
    dew_point: Scale::new(10, 0, 700).shift(-200).per(10.0).celsius(),
    pressure: Scale::new(9, 0, 400).shift(800).unit(100.0),
    water_level: Scale::new(9, 0, 400).shift(-100).per(10.0),
    current_speed: Scale::new(8, 0, 250).per(10.0).unit(KNOT),
    wave_height: Scale::new(8, 0, 250).per(10.0),
    water_temperature: WATER_TEMPERATURE,
    salinity: SALINITY,
    all_set_is_absent: false,
    visibility_flag: false,
};

const NEWER: Layout = Layout {
    wind_speed: Scale::new(7, 0, 125).unit(KNOT).or_more(126),
    air_temperature: AIR_TEMPERATURE,
    dew_point: DEW_POINT,
    pressure: PRESSURE,
    water_level: Scale::new(12, 0, 4000).shift(-1000).per(100.0),
    current_speed: CURRENT_SPEED,
    wave_height: WAVE_HEIGHT,
    water_temperature: Scale::new(10, -100, 500).signed().per(10.0).celsius(),
    salinity: SALINITY.or_more(501),
    all_set_is_absent: true,
    visibility_flag: true,
};

/// Weather and water, the layout of 1/11.
pub(super) fn older(c: &mut Cursor<'_>) -> Option<Application> {
    // The highest number of a signed field stands for no value here, and latitude comes first.
    let mut coordinate = |len: usize, most: i32| {
        let highest = (1i64 << (len - 1)) - 1;
        if c.bits.signed(c.at, len)? == highest {
            c.at += len;
            return Some(None);
        }
        c.coordinate(len, 60_000, most)
    };
    let latitude = coordinate(24, 90)?;
    let longitude = coordinate(25, 180)?;
    // A day is never 0 here: 31 is a day, and no day when the hour and the minute are missing too.
    let day = c.byte(5).filter(|day| *day != 0)?;
    let hour = c.part(5, (0, 23), 31)?;
    let minute = c.part(6, (0, 59), 63)?;
    let day = Some(day).filter(|day| *day != 31 || hour.is_some() || minute.is_some());
    let time = Moment {
        month: None,
        day,
        hour,
        minute,
    };
    values(
        c,
        &OLDER,
        super::position(latitude, longitude),
        None,
        time,
        6,
    )
}

/// Weather and water, the layout of 1/31.
pub(super) fn newer(c: &mut Cursor<'_>) -> Option<Application> {
    let position = c.position()?;
    let accurate = c.flag()?;
    let time = c.day_time()?;
    values(c, &NEWER, position, Some(accurate), time, 10)
}

/// The fields after the time, and the end of the message.
fn values(
    c: &mut Cursor<'_>,
    layout: &Layout,
    position: Option<Position>,
    accurate: Option<bool>,
    time: Moment,
    spare: usize,
) -> Option<Application> {
    let start = c.at;
    let mut weather = fields(c, layout, position, accurate, time)?;
    c.end(spare)?;
    // The lowest pressure together with the lowest water level is no weather: the station sends zeros
    // for what it does not measure.
    let lowest = |scale: Scale| scale.read(0).map(|reading| reading.value);
    if weather.pressure.map(|pressure| pressure.value) == lowest(layout.pressure)
        && weather.water_level == lowest(layout.water_level)
    {
        // In the older layout all bits set is no value in every field.
        let bits = Bits::from_bits((start..c.at).map(|_| true));
        let mut nothing = Cursor { bits: &bits, at: 0 };
        weather = fields(&mut nothing, &OLDER, position, accurate, time)?;
    }
    Some(Application::Weather(Box::new(weather)))
}

/// The fields that both layouts have in the same order.
fn fields(
    c: &mut Cursor<'_>,
    layout: &Layout,
    position: Option<Position>,
    accurate: Option<bool>,
    time: Moment,
) -> Option<Weather> {
    let temperature = |c: &mut Cursor<'_>, scale: Scale| {
        if layout.all_set_is_absent && c.bits.signed(c.at, scale.len)? == -1 {
            c.at += scale.len;
            return Some(None);
        }
        c.value(scale)
    };
    Some(Weather {
        position,
        accurate,
        time,
        wind: Wind {
            speed: c.reading(layout.wind_speed)?,
            gust: c.reading(layout.wind_speed)?,
            direction: c.direction()?,
            gust_direction: c.direction()?,
        },
        air_temperature: temperature(c, layout.air_temperature)?,
        humidity: c.value(HUMIDITY)?,
        dew_point: temperature(c, layout.dew_point)?,
        pressure: c.reading(layout.pressure)?,
        pressure_trend: c.trend()?,
        visibility: if layout.visibility_flag {
            flagged_visibility(c)?
        } else {
            c.reading(Scale::new(8, 0, 250).per(10.0).unit(MILE))?
        },
        water_level: c.value(layout.water_level)?,
        water_level_trend: c.trend()?,
        currents: [
            Current {
                depth: Some(Reading {
                    value: 0.0,
                    bound: Bound::Exact,
                }),
                speed: c.reading(layout.current_speed)?,
                direction: c.direction()?,
            },
            current(c, layout.current_speed, CURRENT_DEPTH)?,
            current(c, layout.current_speed, CURRENT_DEPTH)?,
        ],
        waves: waves(c, layout.wave_height)?,
        swell: waves(c, layout.wave_height)?,
        sea_state: sea_state(c)?,
        water_temperature: temperature(c, layout.water_temperature)?,
        precipitation: c.code(3, 7)?,
        salinity: c.reading(layout.salinity)?,
        ice: c.code(2, 3)?,
    })
}

/// Tenths of a nautical mile after a bit that says "or more".
fn flagged_visibility(c: &mut Cursor<'_>) -> Option<Option<Reading>> {
    let or_more = c.flag()?;
    let visibility = c.value(Scale::new(7, 0, 126).per(10.0).unit(MILE))?;
    Some(visibility.map(|value| Reading {
        value,
        bound: if or_more { Bound::OrMore } else { Bound::Exact },
    }))
}

/// Speed, direction and depth.
fn current(c: &mut Cursor<'_>, speed: Scale, depth: Scale) -> Option<Current> {
    let speed = c.reading(speed)?;
    let direction = c.direction()?;
    let depth = c.reading(depth)?;
    Some(Current {
        depth,
        speed,
        direction,
    })
}

/// Height, period and direction.
fn waves(c: &mut Cursor<'_>, height: Scale) -> Option<Waves> {
    Some(Waves {
        height: c.reading(height)?,
        period: c.value(PERIOD)?,
        direction: c.direction()?,
    })
}

/// 0 to 12; every other number is no value.
fn sea_state(c: &mut Cursor<'_>) -> Option<Option<u8>> {
    let state = c.byte(4)?;
    Some((state <= 12).then_some(state))
}

/// One report of a sensor.
#[derive(Debug, Clone, PartialEq)]
pub struct SensorReport {
    /// Day, hour and minute in UTC.
    pub time: Moment,
    /// The number of the site, 0 to 127.
    pub site: u8,
    /// What the sensor says.
    pub content: SensorContent,
}

/// What a sensor says. A `sensor` is the kind of its value, a code: 0 no data, 1 as measured, 2 as
/// measured and checked, 3 predicted from statistics, 4 forecast, 5 nowcast, 7 no sensor.
#[derive(Debug, Clone, PartialEq)]
pub enum SensorContent {
    /// Where the site is.
    Location {
        /// Its position.
        position: Option<Position>,
        /// Height above mean sea level in metres.
        altitude: Option<Reading>,
        /// Its owner, a code: 1 hydrographic office, 2 inland waterway authority, 3 coastal
        /// directorate, 4 meteorological service, 5 port authority, 6 coast guard.
        owner: Option<u8>,
        /// How long its data is good for, a code: 0 not said, 1 ten minutes, 2 an hour, 3 six hours, 4
        /// twelve hours, 5 a day.
        timeout: Option<u8>,
    },
    /// The name of the site.
    Name(Option<String>),
    /// Wind now and later.
    Wind {
        /// The wind.
        wind: Wind,
        /// Kind of value.
        sensor: u8,
        /// The wind expected. It has no direction of the gust.
        forecast: Wind,
        /// From when the forecast is, in UTC.
        forecast_time: Moment,
        /// For how long it is.
        forecast_duration: Lasting,
    },
    /// Water level now and later, in metres.
    WaterLevel {
        /// The level.
        level: Option<Reading>,
        /// True when it is not relative to the datum.
        absolute: bool,
        /// Which way it goes.
        trend: Option<Trend>,
        /// The datum, a code; see [`datum_name`].
        datum: Option<u8>,
        /// Kind of value.
        sensor: u8,
        /// The level expected.
        forecast: Option<Reading>,
        /// True when the level expected is not relative to the datum.
        forecast_absolute: bool,
        /// From when the forecast is, in UTC.
        forecast_time: Moment,
        /// For how long it is.
        forecast_duration: Lasting,
    },
    /// Currents at three depths.
    Currents {
        /// The currents.
        currents: [Current; 3],
        /// Kind of value.
        sensor: u8,
    },
    /// Currents at two depths, each in three parts.
    CurrentVectors {
        /// The currents.
        currents: [CurrentVector; 2],
        /// Kind of value.
        sensor: u8,
    },
    /// Currents at two places near the site.
    CurrentsNearby([CurrentNearby; 2]),
    /// Swell, waves and the water at the surface.
    Sea {
        /// Swell.
        swell: Waves,
        /// Kind of value of the swell.
        swell_sensor: u8,
        /// Sea state, a number of the Beaufort scale.
        sea_state: Option<u8>,
        /// Temperature of the water in kelvin.
        water_temperature: Option<f64>,
        /// How deep it is measured, in metres.
        water_temperature_depth: Option<Reading>,
        /// Kind of value of the temperature and its depth.
        water_sensor: u8,
        /// Waves made by the wind here.
        waves: Waves,
        /// Kind of value of the waves.
        waves_sensor: u8,
        /// Salinity, kilograms of salt in a kilogram of water.
        salinity: Option<Reading>,
    },
    /// Salt in the water.
    Salinity {
        /// Temperature of the water in kelvin.
        water_temperature: Option<f64>,
        /// Conductivity in siemens per metre.
        conductivity: Option<Reading>,
        /// Pressure of the water in pascals.
        pressure: Option<Reading>,
        /// Salinity, kilograms of salt in a kilogram of water.
        salinity: Option<Reading>,
        /// How the salinity was found, a code: 0 measured, 1 calculated by PSS-78, 2 calculated in
        /// another way.
        method: u8,
        /// Kind of value.
        sensor: u8,
    },
    /// Weather.
    Weather {
        /// Temperature of the air in kelvin.
        air_temperature: Option<f64>,
        /// Kind of value of the temperature.
        air_sensor: u8,
        /// Kind of precipitation, a code of its own: 0 rain, 1 and 2 rain and snow, 3 other. It has no
        /// number for a dry day.
        precipitation: u8,
        /// Visibility in metres.
        visibility: Option<Reading>,
        /// Dew point in kelvin.
        dew_point: Option<f64>,
        /// Kind of value of the dew point.
        dew_point_sensor: u8,
        /// Pressure of the air in pascals.
        pressure: Option<Reading>,
        /// Which way the pressure goes.
        pressure_trend: Option<Trend>,
        /// Kind of value of the pressure.
        pressure_sensor: u8,
        /// Salinity, kilograms of salt in a kilogram of water.
        salinity: Option<Reading>,
    },
    /// Room under something, such as a bridge.
    AirGap {
        /// Height of a ship above its waterline in metres.
        air_draught: Option<Reading>,
        /// Height of the sensor above the water in metres.
        gap: Option<Reading>,
        /// Which way the gap goes.
        trend: Option<Trend>,
        /// The gap expected, in metres.
        forecast: Option<Reading>,
        /// When it is expected, in UTC.
        forecast_time: Moment,
    },
}

/// A current in three parts, in metres per second. The message has no sign for them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurrentVector {
    /// Towards the north.
    pub north: Option<Reading>,
    /// Towards the east.
    pub east: Option<Reading>,
    /// Upwards.
    pub up: Option<Reading>,
    /// Depth in metres.
    pub depth: Option<Reading>,
}

/// A current at a place seen from the site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurrentNearby {
    /// Direction of the place from the site, true.
    pub bearing: Option<Angle>,
    /// Distance of the place in metres.
    pub distance: Option<Reading>,
    /// The current there.
    pub current: Current,
}

const DATUMS: [&str; 14] = [
    "mean lower low water",
    "International Great Lakes datum of 1985",
    "local river datum",
    "station datum",
    "mean higher high water",
    "mean high water",
    "mean sea level",
    "mean low water",
    "National Geodetic Vertical Datum of 1929",
    "North American Vertical Datum of 1988",
    "WGS 84",
    "lowest astronomical tide",
    "pool",
    "gauge",
];

/// The name of the datum of a water level; `None` for a reserved number.
pub fn datum_name(datum: u8) -> Option<&'static str> {
    DATUMS.get(usize::from(datum)).copied()
}

/// Bits of a report and the most of them: 8 fit in the longest message, and the reference says 5.
const REPORT: usize = 112;
const MOST_REPORTS: usize = 8;

/// Whole knots of a sensor, 121 or more being 121.
const SENSOR_WIND: Scale = Scale::new(7, 0, 120).unit(KNOT).or_more(121);
const SENSOR_CURRENT: Scale = Scale::new(8, 0, 245).per(10.0).unit(KNOT).or_more(246);
const SENSOR_DEPTH: Scale = Scale::new(9, 0, 360).or_more(361);
const SENSOR_WAVE: Scale = Scale::new(8, 0, 245).per(10.0).or_more(246);
/// Hundredths of a metre.
const LEVEL: Scale = Scale::new(16, -32766, 32766)
    .signed()
    .per(100.0)
    .or_less(-32767)
    .or_more(32767);
/// Hundredths of a metre.
pub(super) const AIR_GAP: Scale = Scale::new(13, 1, 8190).per(100.0).or_more(8191);

/// The reports of 1/26.
pub(super) fn sensors(c: &mut Cursor<'_>) -> Option<Application> {
    let reports = c.parts(REPORT, MOST_REPORTS)?;
    let start = c.at;
    (0..reports)
        .map(|index| {
            c.at = start + index * REPORT;
            sensor_report(c)
        })
        .collect::<Option<Vec<_>>>()
        .map(Application::Sensors)
}

fn sensor_report(c: &mut Cursor<'_>) -> Option<SensorReport> {
    let kind = c.byte(4)?;
    let time = c.day_time()?;
    let site = c.byte(7)?;
    let content = match kind {
        0 => SensorContent::Location {
            position: c.fine_position()?,
            altitude: c.reading(Scale::new(11, 0, 2000).per(10.0).or_more(2001))?,
            owner: c.code(4, 0)?,
            timeout: c.code(3, 0)?,
        },
        1 => SensorContent::Name(c.text(14)?),
        2 => sensor_wind(c)?,
        3 => sensor_level(c)?,
        4 => SensorContent::Currents {
            currents: [
                current(c, SENSOR_CURRENT, SENSOR_DEPTH)?,
                current(c, SENSOR_CURRENT, SENSOR_DEPTH)?,
                current(c, SENSOR_CURRENT, SENSOR_DEPTH)?,
            ],
            sensor: c.byte(3)?,
        },
        5 => SensorContent::CurrentVectors {
            currents: [vector(c)?, vector(c)?],
            sensor: c.byte(3)?,
        },
        6 => SensorContent::CurrentsNearby([nearby(c)?, nearby(c)?]),
        7 => sensor_sea(c)?,
        8 => SensorContent::Salinity {
            water_temperature: c.value(WATER_TEMPERATURE)?,
            conductivity: c.reading(Scale::new(10, 0, 700).per(100.0).or_more(701))?,
            pressure: c.reading(
                Scale::new(16, 0, 60_000)
                    .per(10.0)
                    .unit(10_000.0)
                    .or_more(60_001),
            )?,
            salinity: c.reading(SALINITY.or_more(501))?,
            method: c.byte(2)?,
            sensor: c.byte(3)?,
        },
        9 => SensorContent::Weather {
            air_temperature: c.value(AIR_TEMPERATURE)?,
            air_sensor: c.byte(3)?,
            precipitation: c.byte(2)?,
            visibility: c.reading(Scale::new(8, 0, 240).per(10.0).unit(MILE).or_more(241))?,
            dew_point: c.value(DEW_POINT)?,
            dew_point_sensor: c.byte(3)?,
            pressure: c.reading(PRESSURE)?,
            pressure_trend: c.trend()?,
            pressure_sensor: c.byte(3)?,
            salinity: c.reading(SALINITY.or_more(501))?,
        },
        10 => SensorContent::AirGap {
            air_draught: c.reading(AIR_GAP)?,
            gap: c.reading(AIR_GAP)?,
            trend: match c.byte(2)? {
                0 => Some(Trend::Steady),
                1 => Some(Trend::Rising),
                2 => Some(Trend::Falling),
                _ => None,
            },
            forecast: c.reading(AIR_GAP)?,
            forecast_time: c.day_time()?,
        },
        _ => return None,
    };
    Some(SensorReport {
        time,
        site,
        content,
    })
}

fn sensor_wind(c: &mut Cursor<'_>) -> Option<SensorContent> {
    Some(SensorContent::Wind {
        wind: Wind {
            speed: c.reading(SENSOR_WIND)?,
            gust: c.reading(SENSOR_WIND)?,
            direction: c.direction()?,
            gust_direction: c.direction()?,
        },
        sensor: c.byte(3)?,
        forecast: Wind {
            speed: c.reading(SENSOR_WIND)?,
            gust: c.reading(SENSOR_WIND)?,
            direction: c.direction()?,
            gust_direction: None,
        },
        forecast_time: c.day_time()?,
        forecast_duration: c.lasting(8)?,
    })
}

fn sensor_level(c: &mut Cursor<'_>) -> Option<SensorContent> {
    let absolute = c.flag()?;
    Some(SensorContent::WaterLevel {
        absolute,
        level: c.reading(LEVEL)?,
        // Not the order of the other messages.
        trend: match c.byte(2)? {
            0 => Some(Trend::Rising),
            1 => Some(Trend::Falling),
            2 => Some(Trend::Steady),
            _ => None,
        },
        datum: c.code(5, 14)?,
        sensor: c.byte(3)?,
        forecast_absolute: c.flag()?,
        forecast: c.reading(LEVEL)?,
        forecast_time: c.day_time()?,
        forecast_duration: c.lasting(8)?,
    })
}

fn sensor_sea(c: &mut Cursor<'_>) -> Option<SensorContent> {
    Some(SensorContent::Sea {
        swell: waves(c, SENSOR_WAVE)?,
        sea_state: sea_state(c)?,
        swell_sensor: c.byte(3)?,
        water_temperature: c.value(WATER_TEMPERATURE)?,
        water_temperature_depth: c.reading(Scale::new(7, 0, 120).per(10.0).or_more(121))?,
        water_sensor: c.byte(3)?,
        waves: waves(c, SENSOR_WAVE)?,
        waves_sensor: c.byte(3)?,
        salinity: c.reading(SALINITY.or_more(501))?,
    })
}

fn vector(c: &mut Cursor<'_>) -> Option<CurrentVector> {
    Some(CurrentVector {
        north: c.reading(SENSOR_CURRENT)?,
        east: c.reading(SENSOR_CURRENT)?,
        up: c.reading(SENSOR_CURRENT)?,
        depth: c.reading(SENSOR_DEPTH)?,
    })
}

fn nearby(c: &mut Cursor<'_>) -> Option<CurrentNearby> {
    Some(CurrentNearby {
        bearing: c.direction()?,
        distance: c.reading(Scale::new(7, 0, 120).or_more(121))?,
        current: current(c, SENSOR_CURRENT, SENSOR_DEPTH)?,
    })
}

/// Weather seen from a ship.
#[derive(Debug, Clone, PartialEq)]
pub struct ShipWeather {
    /// The name of the place.
    pub place: Option<String>,
    /// Where it was seen.
    pub position: Option<Position>,
    /// Day, hour and minute in UTC.
    pub time: Moment,
    /// The weather, a code; see [`present_weather_name`].
    pub weather: Option<u8>,
    /// Visibility in metres.
    pub visibility: Option<Reading>,
    /// Relative humidity, 0 to 1.
    pub humidity: Option<f64>,
    /// Mean speed of the wind over ten minutes, in metres per second.
    pub wind_speed: Option<f64>,
    /// Where the wind comes from, true.
    pub wind_direction: Option<Angle>,
    /// Pressure of the air in pascals.
    pub pressure: Option<Reading>,
    /// How the pressure changes, a number of the FM 13 code of the WMO.
    pub pressure_tendency: u8,
    /// Temperature of the air in kelvin.
    pub air_temperature: Option<f64>,
    /// Temperature of the water in kelvin.
    pub water_temperature: Option<f64>,
    /// Waves made by the wind here.
    pub waves: Waves,
    /// Swell.
    pub swell: Waves,
}

const PRESENT_WEATHER: [&str; 8] = [
    "clear",
    "cloudy",
    "rain",
    "fog",
    "snow",
    "typhoon or hurricane",
    "monsoon",
    "thunderstorm",
];

/// The name of the weather that a ship sees; `None` for a reserved number.
pub fn present_weather_name(weather: u8) -> Option<&'static str> {
    PRESENT_WEATHER.get(usize::from(weather)).copied()
}

/// Where wind or swell comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arrives {
    /// There is none.
    Calm,
    /// From this direction.
    From(Angle),
}

/// Swell of one direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Swell {
    /// Where it comes from, true.
    pub from: Option<Arrives>,
    /// Period in seconds.
    pub period: Option<f64>,
    /// Height in metres.
    pub height: Option<f64>,
}

/// Weather seen from a ship, with codes of the World Meteorological Organization. A field that names
/// a table has a number of that table; "table 020003" is the BUFR table 0 20 003.
#[derive(Debug, Clone, PartialEq)]
pub struct CodedShipWeather {
    /// Where it was seen.
    pub position: Option<Position>,
    /// Month, day, hour and minute in UTC; the end of the ten minutes of the message.
    pub time: Moment,
    /// Course over ground, true.
    pub course: Option<Angle>,
    /// Speed over ground in metres per second.
    pub speed: Option<Reading>,
    /// Heading, true.
    pub heading: Option<Angle>,
    /// Pressure at sea level in pascals.
    pub pressure: Option<f64>,
    /// Change of the pressure in three hours, in pascals.
    pub pressure_change: Option<f64>,
    /// How the pressure changes, table 010063.
    pub pressure_tendency: Option<u8>,
    /// Where the true wind comes from, true.
    pub wind_from: Option<Arrives>,
    /// Speed of the true wind in metres per second.
    pub wind_speed: Option<f64>,
    /// Where the apparent wind comes from, relative to the bow, clockwise.
    pub apparent_wind_from_bow: Option<Arrives>,
    /// Speed of the apparent wind in metres per second.
    pub apparent_wind_speed: Option<f64>,
    /// Speed of the strongest gust in metres per second.
    pub gust_speed: Option<f64>,
    /// Where the strongest gust comes from, true.
    pub gust_from: Option<Arrives>,
    /// Temperature of the air in kelvin.
    pub air_temperature: Option<f64>,
    /// Relative humidity, 0 to 1.
    pub humidity: Option<f64>,
    /// Temperature of the water at the surface in kelvin.
    pub water_temperature: Option<f64>,
    /// Visibility in metres.
    pub visibility: Option<f64>,
    /// Weather now, table 020003.
    pub weather: Option<u16>,
    /// Weather before, tables 020004 and 020005 of the two.
    pub past_weather: [Option<u8>; 2],
    /// How much of the sky has clouds, 0 to 1.
    pub cloud_cover: Option<f64>,
    /// Amount of low clouds, table 020011.
    pub low_cloud_amount: Option<u8>,
    /// Type of the low, middle and high clouds, table 020012.
    pub cloud_types: [Option<u8>; 3],
    /// Height of the base of the clouds in metres.
    pub cloud_base: Option<Reading>,
    /// Period of the waves made by the wind, in seconds.
    pub wave_period: Option<f64>,
    /// Height of the waves made by the wind, in metres.
    pub wave_height: Option<f64>,
    /// The first and the second swell.
    pub swells: [Swell; 2],
    /// Thickness of the ice on the ship in metres.
    pub ice_deposit: Option<f64>,
    /// How fast that ice grows, table 020032.
    pub ice_rate: Option<u8>,
    /// Why that ice grows, table 020033.
    pub ice_cause: Option<u8>,
    /// Concentration of the ice at sea, table 020034.
    pub sea_ice_concentration: Option<u8>,
    /// Amount and type of the ice at sea, table 020035.
    pub sea_ice_type: Option<u8>,
    /// Situation in the ice, table 020036.
    pub sea_ice_situation: Option<u8>,
    /// Development of the ice at sea, table 020037.
    pub sea_ice_development: Option<u8>,
    /// Direction of the edge of the ice, true.
    pub ice_edge: Option<Angle>,
}

/// Either variant of 1/21, which its first bit tells apart.
pub(super) fn from_ship(c: &mut Cursor<'_>) -> Option<Application> {
    if c.flag()? {
        coded_ship_weather(c)
    } else {
        ship_weather(c)
    }
}

fn ship_weather(c: &mut Cursor<'_>) -> Option<Application> {
    const HEIGHT: Scale = Scale::new(8, 0, 250).per(10.0);
    let place = c.text(20)?;
    let position = c.position()?;
    let time = c.day_time()?;
    let weather = c.code(4, 8)?;
    let visibility = flagged_visibility(c)?;
    let humidity = c.value(HUMIDITY)?;
    let wind_speed = c.value(WIND_SPEED)?;
    let wind_direction = c.direction()?;
    let pressure = c.reading(PRESSURE)?;
    let pressure_tendency = c.byte(4)?;
    let air_temperature = c.value(AIR_TEMPERATURE)?;
    let water_temperature = c.value(WATER_TEMPERATURE)?;
    // The period comes first for the waves, and last for the swell.
    let wave_period = c.value(PERIOD)?;
    let waves = Waves {
        height: c.reading(HEIGHT)?,
        period: wave_period,
        direction: c.direction()?,
    };
    let swell_height = c.reading(HEIGHT)?;
    let swell_direction = c.direction()?;
    let swell = Waves {
        height: swell_height,
        period: c.value(PERIOD)?,
        direction: swell_direction,
    };
    c.end(3)?;
    Some(Application::ShipWeather(Box::new(ShipWeather {
        place,
        position,
        time,
        weather,
        visibility,
        humidity,
        wind_speed,
        wind_direction,
        pressure,
        pressure_tendency,
        air_temperature,
        water_temperature,
        waves,
        swell,
    })))
}

fn coded_ship_weather(c: &mut Cursor<'_>) -> Option<Application> {
    /// Half metres per second.
    const SPEED: Scale = Scale::new(8, 0, 254).per(2.0);
    let weather = CodedShipWeather {
        position: {
            // Hundredths of a degree from -180 and from -90.
            let longitude = hundredths(c, 16, 180)?;
            let latitude = hundredths(c, 15, 90)?;
            super::position(latitude, longitude)
        },
        time: Moment {
            month: c.part(4, (1, 12), 15)?,
            day: c.part(6, (1, 31), 63)?,
            hour: c.part(5, (0, 23), 31)?,
            minute: c.part(3, (0, 5), 7)?.map(|tens| tens * 10),
        },
        course: c.angle(7, 0, 72, 5)?,
        speed: c.reading(Scale::new(5, 0, 29).per(2.0).or_more(30))?,
        heading: c.angle(7, 1, 72, 5)?,
        pressure: c.value(Scale::new(11, 0, 2000).shift(9000).per(10.0).unit(100.0))?,
        pressure_change: c.value(Scale::new(10, 0, 1000).shift(-500).per(10.0).unit(100.0))?,
        pressure_tendency: c.code(4, 15)?,
        wind_from: arrives(c, 7, 72, 5)?,
        wind_speed: c.value(SPEED)?,
        apparent_wind_from_bow: arrives(c, 7, 72, 5)?,
        apparent_wind_speed: c.value(SPEED)?,
        gust_speed: c.value(SPEED)?,
        gust_from: arrives(c, 7, 72, 5)?,
        air_temperature: c.value(Scale::new(10, 0, 1000).shift(2230).per(10.0))?,
        humidity: c.value(HUMIDITY)?,
        water_temperature: c.value(Scale::new(9, 0, 500).shift(2680).per(10.0))?,
        visibility: c
            .value(Scale::new(6, 0, 62))?
            .map(|root| root * root * 13.073),
        weather: Some(c.word(9)?).filter(|code| *code != 511),
        past_weather: [c.code(5, 31)?, c.code(5, 31)?],
        cloud_cover: c.value(Scale::new(4, 0, 10).per(10.0))?,
        low_cloud_amount: c.code(4, 15)?,
        cloud_types: [c.code(6, 63)?, c.code(6, 63)?, c.code(6, 63)?],
        cloud_base: cloud_base(c)?,
        wave_period: c.value(Scale::new(5, 0, 30))?,
        wave_height: c.value(Scale::new(6, 0, 60).per(2.0))?,
        swells: [swell(c)?, swell(c)?],
        ice_deposit: c.value(Scale::new(7, 0, 126).per(100.0))?,
        ice_rate: c.code(3, 7)?,
        ice_cause: c.code(3, 7)?,
        sea_ice_concentration: c.code(5, 31)?,
        sea_ice_type: c.code(4, 15)?,
        sea_ice_situation: c.code(5, 31)?,
        sea_ice_development: c.code(5, 31)?,
        ice_edge: c.angle(4, 1, 8, 45)?,
    };
    c.end(0)?;
    Some(Application::CodedShipWeather(Box::new(weather)))
}

/// A coordinate in hundredths of a degree above `-most`; all bits set is no value.
fn hundredths(c: &mut Cursor<'_>, len: usize, most: i32) -> Option<Option<f64>> {
    let raw = i32::try_from(c.unsigned(len)?).ok()?;
    if raw == (1 << len) - 1 {
        return Some(None);
    }
    (raw <= most * 200).then(|| Some(f64::from(raw - most * 100) / 100.0))
}

/// A direction in steps of `step` degrees, 0 being calm.
fn arrives(c: &mut Cursor<'_>, len: usize, highest: u16, step: u16) -> Option<Option<Arrives>> {
    if c.bits.unsigned(c.at, len)? == 0 {
        c.at += len;
        return Some(Some(Arrives::Calm));
    }
    Some(c.angle(len, 1, highest, step)?.map(Arrives::From))
}

fn swell(c: &mut Cursor<'_>) -> Option<Swell> {
    Some(Swell {
        from: arrives(c, 6, 36, 10)?,
        period: c.value(Scale::new(5, 0, 30))?,
        height: c.value(Scale::new(6, 0, 60).per(2.0))?,
    })
}

/// The square of the number times 0.16 m, 126 being more than 2500 m.
fn cloud_base(c: &mut Cursor<'_>) -> Option<Option<Reading>> {
    let base = c.reading(Scale::new(7, 0, 125).or_more(126))?;
    Some(base.map(|reading| Reading {
        value: match reading.bound {
            Bound::OrMore => 2500.0,
            _ => reading.value * reading.value * 0.16,
        },
        bound: reading.bound,
    }))
}

#[cfg(test)]
pub(super) mod tests;
