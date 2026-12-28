//! An AIS report of another station as `!AIVDM` sentences (ITU-R M.1371) or NMEA 2000 messages.
//!
//! The engine's model says what a station reported, not which message it came in, so the message is
//! chosen by what the report holds. What the model does not keep (the repeat indicator, RAIM, the
//! radio's state, the positioning device) is sent as "not available" or left at its neutral value.

use engine_api::{
    Aid, BeaconState, Fix, Kind, KindReport, Motion, MotionReport, NavigationStatus, Replaces,
    SafetyText, Size, Static, TargetReport, TurnRate, Voyage,
};
use geodesy::Position;

use super::super::{Outgoing, OutputMessage, Protocol, Sentence};
use crate::n2k::pgn::{self, FieldValue, Value, definitions, encode};
use crate::nmea0183::checksum;
use crate::nmea0183::parse::KNOT;

/// What one message of a report says.
enum Message<'a> {
    Position(u8, &'a MotionReport),
    ClassBExtended(&'a MotionReport, Option<&'a str>, Option<&'a Static>),
    Base(&'a MotionReport),
    Aircraft(&'a MotionReport),
    Aton(&'a MotionReport, &'a Aid, Option<&'a str>, Option<Size>),
    LongRange(&'a MotionReport),
    ClassAStatic(Option<&'a str>, &'a Static, &'a Voyage),
    NameOnly(&'a str),
    ClassBStatic(&'a Static),
    Safety(Option<u32>, String),
}

/// The text a locating beacon says its state with (SPEC-0073); a state that is not known has none.
fn beacon_text(mmsi: u32, state: BeaconState) -> Option<&'static str> {
    let kind = mmsi / 1_000_000;
    Some(match (kind, state) {
        (970, BeaconState::Active) => "SART ACTIVE",
        (970, BeaconState::Test) => "SART TEST",
        (970, BeaconState::Off) => "SART OFF",
        (972, BeaconState::Active) => "MOB ACTIVE",
        (972, BeaconState::Test) => "MOB TEST",
        (972, BeaconState::Off) => "MOB OFF",
        (972, BeaconState::Cancelled) => "MOB CANCEL",
        (974, BeaconState::Active) => "EPIRB ACTIVE",
        (974, BeaconState::Test) => "EPIRB TEST",
        (974, BeaconState::Off) => "EPIRB OFF",
        (974, BeaconState::Cancelled) => "EPIRB CANCEL",
        _ => return None,
    })
}

/// The messages that say what the report says. An area or a moving aid's outline is not one of them: no
/// message of the other protocol carries it, and the aid's point alone would read as all of it.
fn messages<'a>(mmsi: u32, report: &'a TargetReport) -> Vec<Message<'a>> {
    let mut out = Vec::new();
    if report.extent.is_some() || report.aid.is_some_and(|aid| aid.station.is_some()) {
        return out;
    }
    let kind = match report.kind {
        Some(KindReport::Is(kind) | KindReport::Perhaps(kind)) => Some(kind),
        None => None,
    };
    let name = report.name.as_ref().and_then(|name| name.as_deref());
    let data = report.data.as_ref();
    if let Some(motion) = &report.motion {
        let message = if motion.motion.coarse {
            Some(Message::LongRange(motion))
        } else {
            match (kind, report.aid.as_ref()) {
                (Some(Kind::ClassA), _) => Some(Message::Position(1, motion)),
                (Some(Kind::ClassB), _) if report.name.is_none() && data.is_none() => {
                    Some(Message::Position(18, motion))
                }
                (Some(Kind::ClassB), _) => Some(Message::ClassBExtended(
                    motion,
                    name,
                    data.map(|report| &report.data),
                )),
                (Some(Kind::BaseStation), _) => Some(Message::Base(motion)),
                // The answer to a UTC request, which says nothing of what its sender is.
                (None, None) if motion.replaces == Replaces::NotFresh => {
                    Some(Message::Base(motion))
                }
                (Some(Kind::Aircraft), _) => Some(Message::Aircraft(motion)),
                (Some(Kind::AidToNavigation), Some(aid)) => Some(Message::Aton(
                    motion,
                    aid,
                    name,
                    data.and_then(|report| report.data.size),
                )),
                _ => None,
            }
        };
        out.extend(message);
    } else if let Some(voyage) = &report.voyage {
        if let Some(data) = data {
            out.push(Message::ClassAStatic(name, &data.data, voyage));
        }
    } else if let Some(data) = data {
        out.push(Message::ClassBStatic(&data.data));
    } else if let Some(name) = name {
        out.push(Message::NameOnly(name));
    }
    if let Some(SafetyText { to, text }) = &report.safety {
        out.push(Message::Safety(*to, text.to_string()));
    } else if let Some(text) = report.beacon.and_then(|state| beacon_text(mmsi, state)) {
        out.push(Message::Safety(None, text.to_owned()));
    }
    out
}

/// What to send for the report of a station; nothing when the protocol cannot say it.
pub(super) fn write(
    protocol: Protocol,
    mmsi: u32,
    report: &TargetReport,
    sequence: u8,
) -> Vec<Outgoing> {
    // A position that is said to be old is relayed only where that is said too: in a long range report.
    if report
        .motion
        .as_ref()
        .is_some_and(|motion| motion.outdated && !motion.motion.coarse)
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    for message in messages(mmsi, report) {
        match protocol {
            Protocol::Nmea0183 => out.extend(sentences(&bits(mmsi, &message), sequence)),
            Protocol::Nmea2000 => {
                out.extend(payload(mmsi, &message).map(Outgoing::from));
            }
        }
    }
    out
}

// Sentences.

/// Bits, most significant first.
#[derive(Default)]
struct Writer(Vec<bool>);

impl Writer {
    fn put(&mut self, value: u64, width: usize) {
        self.0.extend((0..width).rev().map(|i| value >> i & 1 == 1));
    }

    fn signed(&mut self, value: i64, width: usize) {
        self.put(value as u64, width);
    }

    fn flag(&mut self, flag: bool) {
        self.0.push(flag);
    }

    /// Six-bit characters, cut or padded with `@` to `chars`.
    fn text(&mut self, text: &str, chars: usize) {
        let mut codes = text.bytes().filter_map(six_bit).take(chars);
        for _ in 0..chars {
            self.put(u64::from(codes.next().unwrap_or(0)), 6);
        }
    }

    fn header(message_type: u8, mmsi: u32) -> Self {
        let mut bits = Self::default();
        bits.put(u64::from(message_type), 6);
        bits.put(0, 2);
        bits.put(u64::from(mmsi), 30);
        bits
    }
}

/// The code of a character: `@` to `_` are 0 to 31, space to `?` 32 to 63.
fn six_bit(byte: u8) -> Option<u8> {
    match byte.to_ascii_uppercase() {
        c @ b'@'..=b'_' => Some(c - 64),
        c @ b' '..=b'?' => Some(c),
        _ => None,
    }
}

/// A coordinate in ten-thousandths of a minute, or in tenths when `coarse`; 181 or 91 degrees when
/// there is none.
fn coordinate(degrees: Option<f64>, absent: f64, coarse: bool) -> i64 {
    let per_degree = if coarse { 600.0 } else { 600_000.0 };
    (degrees.unwrap_or(absent) * per_degree).round() as i64
}

fn position(bits: &mut Writer, position: Option<Position>, coarse: bool) {
    let (lon, lat) = if coarse { (18, 17) } else { (28, 27) };
    bits.signed(
        coordinate(position.map(|p| p.longitude_degrees()), 181.0, coarse),
        lon,
    );
    bits.signed(
        coordinate(position.map(|p| p.latitude_degrees()), 91.0, coarse),
        lat,
    );
}

/// A count of `step`s, at most `most`; `absent` when there is no value.
fn scaled(value: Option<f64>, step: f64, most: u64, absent: u64) -> u64 {
    value.map_or(absent, |value| {
        ((value / step).round().max(0.0) as u64).min(most)
    })
}

fn speed_tenths(speed: Option<f64>) -> u64 {
    scaled(speed, KNOT / 10.0, 1022, 1023)
}

fn course_tenths(motion: &Motion) -> u64 {
    motion.course.map_or(3600, |course| {
        (course.degrees().rem_euclid(360.0) * 10.0).round() as u64 % 3600
    })
}

fn heading(motion: &Motion) -> u64 {
    motion.heading.map_or(511, |heading| {
        heading.degrees().rem_euclid(360.0).round() as u64 % 360
    })
}

/// The time stamp of a report: its second, or why it has none.
fn time_stamp(motion: &MotionReport) -> u64 {
    match motion.motion.fix {
        Some(Fix::Manual) => 61,
        Some(Fix::DeadReckoning) => 62,
        Some(Fix::Inoperative) => 63,
        _ => motion.second.map_or(60, u64::from),
    }
}

fn status_code(status: Option<NavigationStatus>) -> u64 {
    use NavigationStatus as S;
    match status {
        Some(S::UnderWayEngine) => 0,
        Some(S::AtAnchor) => 1,
        Some(S::NotUnderCommand) => 2,
        Some(S::RestrictedManoeuvrability) => 3,
        Some(S::ConstrainedByDraught) => 4,
        Some(S::Moored) => 5,
        Some(S::Aground) => 6,
        Some(S::Fishing) => 7,
        Some(S::UnderWaySailing) => 8,
        Some(S::TowingAstern) => 11,
        Some(S::PushingAhead) => 12,
        Some(S::BeaconActive) => 14,
        Some(S::Reserved) => 13,
        None => 15,
    }
}

/// `ROTais`: 4.733 times the root of the degrees a minute.
fn turn(rate: Option<TurnRate>) -> i64 {
    match rate {
        Some(TurnRate::Rate(rate)) => {
            let per_minute = rate.to_degrees() * 60.0;
            let raw = (4.733 * per_minute.abs().sqrt()).round().min(126.0) as i64;
            if per_minute < 0.0 { -raw } else { raw }
        }
        Some(TurnRate::ToStarboard) => 127,
        Some(TurnRate::ToPort) => -127,
        None => -128,
    }
}

/// The distances to bow, stern, port and starboard; all zero when the size is not given.
fn dimensions(size: Option<Size>) -> [u64; 4] {
    match size {
        Some(Size::Dimensions {
            to_bow,
            to_stern,
            to_port,
            to_starboard,
        }) => [
            u64::from(to_bow.min(511)),
            u64::from(to_stern.min(511)),
            u64::from(to_port.min(63)),
            u64::from(to_starboard.min(63)),
        ],
        _ => [0; 4],
    }
}

fn put_dimensions(bits: &mut Writer, size: Option<Size>) {
    let [bow, stern, port, starboard] = dimensions(size);
    bits.put(bow, 9);
    bits.put(stern, 9);
    bits.put(port, 6);
    bits.put(starboard, 6);
}

fn bits(mmsi: u32, message: &Message<'_>) -> Vec<bool> {
    match *message {
        Message::Position(1, report) => {
            let motion = &report.motion;
            let mut b = Writer::header(1, mmsi);
            b.put(status_code(motion.status), 4);
            b.signed(turn(motion.turn_rate), 8);
            b.put(speed_tenths(motion.speed), 10);
            b.flag(motion.high_accuracy);
            position(&mut b, motion.position, false);
            b.put(course_tenths(motion), 12);
            b.put(heading(motion), 9);
            b.put(time_stamp(report), 6);
            b.put(0, 2 + 3 + 1 + 19);
            b.0
        }
        Message::Position(_, report) => {
            let motion = &report.motion;
            let mut b = Writer::header(18, mmsi);
            b.put(0, 8);
            b.put(speed_tenths(motion.speed), 10);
            b.flag(motion.high_accuracy);
            position(&mut b, motion.position, false);
            b.put(course_tenths(motion), 12);
            b.put(heading(motion), 9);
            b.put(time_stamp(report), 6);
            // Regional bits, unit flags all off (not carrier sense), mode, RAIM and radio state.
            b.put(0, 2 + 6 + 1 + 20);
            b.0
        }
        Message::ClassBExtended(report, name, data) => {
            let motion = &report.motion;
            let mut b = Writer::header(19, mmsi);
            b.put(0, 8);
            b.put(speed_tenths(motion.speed), 10);
            b.flag(motion.high_accuracy);
            position(&mut b, motion.position, false);
            b.put(course_tenths(motion), 12);
            b.put(heading(motion), 9);
            b.put(time_stamp(report), 6);
            b.put(0, 4);
            b.text(name.unwrap_or(""), 20);
            b.put(u64::from(data.and_then(|d| d.ship_type).unwrap_or(0)), 8);
            put_dimensions(&mut b, data.and_then(|d| d.size));
            b.put(0, 4);
            // RAIM off, no data terminal (1), autonomous.
            b.put(0, 1);
            b.put(1, 1);
            b.put(0, 1 + 4);
            b.0
        }
        Message::Base(report) => {
            let motion = &report.motion;
            let answer = report.replaces == Replaces::NotFresh;
            let mut b = Writer::header(if answer { 11 } else { 4 }, mmsi);
            // The date and the time are not kept, so they are not available.
            b.put(0, 14 + 4 + 5);
            b.put(24, 5);
            b.put(60, 6);
            b.put(60, 6);
            b.flag(motion.high_accuracy);
            position(&mut b, motion.position, false);
            b.put(0, 4 + 10 + 1 + 19);
            b.0
        }
        Message::Aircraft(report) => {
            let motion = &report.motion;
            let mut b = Writer::header(9, mmsi);
            b.put(scaled(motion.altitude, 1.0, 4094, 4095), 12);
            b.put(scaled(motion.speed, KNOT, 1022, 1023), 10);
            b.flag(motion.high_accuracy);
            position(&mut b, motion.position, false);
            b.put(course_tenths(motion), 12);
            b.put(time_stamp(report), 6);
            // Altitude from GNSS, regional bits, no data terminal, then assigned, RAIM and radio state.
            b.put(0, 1 + 7);
            b.put(1, 1);
            b.put(0, 3 + 1 + 1 + 20);
            b.0
        }
        Message::Aton(report, aid, name, size) => {
            let motion = &report.motion;
            let mut b = Writer::header(21, mmsi);
            b.put(u64::from(aid.aid_type), 5);
            let name = name.unwrap_or("");
            b.text(name, 20);
            b.flag(motion.high_accuracy);
            position(&mut b, motion.position, false);
            put_dimensions(&mut b, size);
            b.put(0, 4);
            b.put(time_stamp(report), 6);
            b.flag(aid.off_position == Some(true));
            b.put(0, 8 + 1);
            b.flag(aid.virtual_aid == Some(true));
            b.put(0, 2);
            // The rest of a long name.
            let rest: String = name.chars().skip(20).take(14).collect();
            let chars = rest.len();
            if chars > 0 {
                b.text(&rest, chars);
            }
            b.0
        }
        Message::LongRange(report) => {
            let motion = &report.motion;
            let mut b = Writer::header(27, mmsi);
            b.flag(motion.high_accuracy);
            b.flag(false);
            b.put(status_code(motion.status), 4);
            position(&mut b, motion.position, true);
            b.put(scaled(motion.speed, KNOT, 62, 63), 6);
            b.put(
                motion.course.map_or(511, |course| {
                    course.degrees().rem_euclid(360.0).round() as u64 % 360
                }),
                9,
            );
            b.flag(report.outdated);
            b.put(0, 1);
            b.0
        }
        Message::ClassAStatic(name, data, voyage) => {
            let mut b = Writer::header(5, mmsi);
            b.put(0, 2);
            b.put(u64::from(data.imo.unwrap_or(0)), 30);
            b.text(data.call_sign.as_deref().unwrap_or(""), 7);
            b.text(name.unwrap_or(""), 20);
            b.put(u64::from(data.ship_type.unwrap_or(0)), 8);
            put_dimensions(&mut b, data.size);
            b.put(0, 4);
            let eta = voyage.arrival;
            b.put(u64::from(eta.month.unwrap_or(0)), 4);
            b.put(u64::from(eta.day.unwrap_or(0)), 5);
            b.put(u64::from(eta.hour.unwrap_or(24)), 5);
            b.put(u64::from(eta.minute.unwrap_or(60)), 6);
            b.put(scaled(voyage.draught, 0.1, 255, 0), 8);
            b.text(voyage.destination.as_deref().unwrap_or(""), 20);
            b.put(1, 1);
            b.put(0, 1);
            b.0
        }
        Message::NameOnly(name) => {
            let mut b = Writer::header(24, mmsi);
            b.put(0, 2);
            b.text(name, 20);
            b.0
        }
        Message::ClassBStatic(data) => {
            let mut b = Writer::header(24, mmsi);
            b.put(1, 2);
            b.put(u64::from(data.ship_type.unwrap_or(0)), 8);
            // Vendor, model and serial number are not kept.
            b.put(0, 18 + 4 + 20);
            b.text(data.call_sign.as_deref().unwrap_or(""), 7);
            match data.size {
                Some(Size::MotherShip(ship)) => b.put(u64::from(ship), 30),
                size => put_dimensions(&mut b, size),
            }
            b.put(0, 4 + 2);
            b.0
        }
        Message::Safety(to, ref text) => {
            let mut b = Writer::header(if to.is_some() { 12 } else { 14 }, mmsi);
            if let Some(to) = to {
                b.put(0, 2);
                b.put(u64::from(to), 30);
                b.put(0, 2);
            } else {
                b.put(0, 2);
            }
            b.text(text, text.chars().count().min(156));
            b.0
        }
    }
}

/// The most characters of payload in one sentence, so that it is at most 82 long with its end.
const PAYLOAD: usize = 60;

/// The bits as `!AIVDM` sentences. The talker is that of an AIS receiver, the only one that displays
/// take these from.
fn sentences(bits: &[bool], sequence: u8) -> Vec<Outgoing> {
    let fill = (6 - bits.len() % 6) % 6;
    let armored: Vec<char> = bits
        .chunks(6)
        .map(|chunk| {
            let value = (0..6).fold(0u8, |v, i| v * 2 + u8::from(chunk.get(i) == Some(&true)));
            char::from(value + if value < 40 { 48 } else { 56 })
        })
        .collect();
    let parts: Vec<String> = armored
        .chunks(PAYLOAD)
        .map(|part| part.iter().collect())
        .collect();
    let total = parts.len();
    parts
        .into_iter()
        .enumerate()
        .map(|(at, payload)| {
            let number = at + 1;
            let id = if total > 1 {
                (sequence % 10).to_string()
            } else {
                String::new()
            };
            let fill = if number == total { fill } else { 0 };
            let body = format!("AIVDM,{total},{number},{id},,{payload},{fill}");
            Outgoing::from(Sentence(format!("!{body}*{:02X}", checksum(&body))))
        })
        .collect()
}

// Messages.

struct Fields<'a>(Vec<FieldValue<'a>>);

impl<'a> Fields<'a> {
    fn set(&mut self, id: &'static str, value: Value<'a>) {
        self.0.push(FieldValue {
            id,
            repetition: 0,
            inner: 0,
            value,
        });
    }

    fn number(&mut self, id: &'static str, value: Option<f64>) {
        if let Some(value) = value {
            self.set(id, Value::Number(value));
        }
    }

    fn code(&mut self, id: &'static str, value: impl Into<u64>) {
        self.set(id, Value::Code(value.into()));
    }

    fn text(&mut self, id: &'static str, value: Option<&'a str>) {
        if let Some(value) = value {
            self.set(id, Value::Text(value.into()));
        }
    }

    /// A status that is not given is left out.
    fn status(&mut self, status: Option<NavigationStatus>) {
        if status.is_some() {
            self.code("navStatus", status_code(status));
        }
    }

    fn position(&mut self, position: Option<Position>) {
        self.number(
            "latitude",
            position.map(|p| p.latitude_degrees().to_radians()),
        );
        self.number(
            "longitude",
            position.map(|p| p.longitude_degrees().to_radians()),
        );
    }

    fn motion(&mut self, report: &MotionReport) {
        let motion = &report.motion;
        self.position(motion.position);
        self.code("positionAccuracy", motion.high_accuracy);
        self.code("timeStamp", time_stamp(report));
    }

    fn over_ground(&mut self, motion: &Motion) {
        self.number("cog", motion.course.map(|c| turn_of(c.radians())));
        self.number("sog", motion.speed);
    }

    /// Length, beam and the reference point's distances from the starboard side and the bow.
    fn size(&mut self, size: Option<Size>, names: [&'static str; 4]) {
        let [bow, stern, port, starboard] = dimensions(size).map(|metres| metres as f64);
        if bow + stern + port + starboard > 0.0 {
            let [length, beam, from_starboard, from_bow] = names;
            self.number(length, Some(bow + stern));
            self.number(beam, Some(port + starboard));
            self.number(from_starboard, Some(starboard));
            self.number(from_bow, Some(bow));
        }
    }
}

/// The fields a message cannot be without and the model does not keep: each at the value that claims
/// nothing.
fn neutral(of: u32, f: &mut Fields<'_>) {
    let zero: &[&'static str] = match of {
        129_038 => &["raim", "communicationState", "specialManeuverIndicator"],
        129_039 => &[
            "raim",
            "communicationState",
            "unitType",
            "integratedDisplay",
            "dsc",
            "band",
            "canHandleMsg22",
            "aisMode",
            "aisCommunicationState",
        ],
        129_040 => &["raim", "aisMode"],
        129_041 => &["raim", "assignedModeFlag"],
        129_793 => &["raim", "communicationState"],
        129_794 => &["aisVersionIndicator"],
        129_801 => &["retransmitFlag"],
        129_798 => &["raim", "communicationState"],
        129_813 => &["raim"],
        _ => &[],
    };
    for &id in zero {
        f.code(id, 0_u8);
    }
    // No data terminal.
    if matches!(of, 129_040 | 129_794 | 129_798) {
        f.code("dte", 1_u8);
    }
}

fn turn_of(radians: f64) -> f64 {
    radians.rem_euclid(core::f64::consts::TAU)
}

fn payload(mmsi: u32, message: &Message<'_>) -> Option<OutputMessage> {
    let mut f = Fields(Vec::new());
    let mut unfixed = false;
    let (of, message_type, sender): (u32, u8, &'static str) = match *message {
        Message::Position(1, report) => {
            f.motion(report);
            f.over_ground(&report.motion);
            f.number(
                "heading",
                report.motion.heading.map(|h| turn_of(h.radians())),
            );
            if let Some(TurnRate::Rate(rate)) = report.motion.turn_rate {
                f.number("rateOfTurn", Some(rate));
            }
            f.status(report.motion.status);
            (129_038, 1, "userId")
        }
        Message::Position(_, report) => {
            f.motion(report);
            f.over_ground(&report.motion);
            f.number(
                "heading",
                report.motion.heading.map(|h| turn_of(h.radians())),
            );
            (129_039, 18, "userId")
        }
        Message::ClassBExtended(report, name, data) => {
            f.motion(report);
            f.over_ground(&report.motion);
            f.number(
                "trueHeading",
                report.motion.heading.map(|h| turn_of(h.radians())),
            );
            f.text("name", name);
            if let Some(ship_type) = data.and_then(|d| d.ship_type) {
                f.code("typeOfShip", ship_type);
            }
            f.size(
                data.and_then(|d| d.size),
                [
                    "length",
                    "beam",
                    "positionReferenceFromStarboard",
                    "positionReferenceFromBow",
                ],
            );
            (129_040, 19, "userId")
        }
        Message::Base(report) => {
            f.position(report.motion.position);
            f.code("positionAccuracy", report.motion.high_accuracy);
            let answer = report.replaces == Replaces::NotFresh;
            (129_793, if answer { 11 } else { 4 }, "userId")
        }
        Message::Aircraft(report) => {
            f.motion(report);
            f.over_ground(&report.motion);
            f.number("altitude", report.motion.altitude);
            (129_798, 9, "userId")
        }
        Message::Aton(report, aid, name, size) => {
            f.motion(report);
            f.code("atonType", aid.aid_type);
            f.text("atonName", name);
            // The flag means something only with the second of the fix, and the message cannot be
            // without it: with no second, one is written for the encoder and taken out again.
            f.code("offPositionIndicator", aid.off_position == Some(true));
            unfixed = report.second.is_none();
            if unfixed {
                f.0.retain(|value| value.id != "timeStamp");
                f.code("timeStamp", 0_u8);
            }
            f.code("virtualAtonFlag", aid.virtual_aid == Some(true));
            f.size(
                size,
                [
                    "lengthDiameter",
                    "beamDiameter",
                    "positionReferenceFromStarboardEdge",
                    "positionReferenceFromTrueNorthFacingEdge",
                ],
            );
            (129_041, 21, "userId")
        }
        Message::LongRange(report) => {
            let motion = &report.motion;
            f.position(motion.position);
            f.code("positionAccuracy", motion.high_accuracy);
            f.status(motion.status);
            f.number(
                "positionLatency",
                Some(f64::from(u8::from(report.outdated))),
            );
            f.over_ground(motion);
            (129_813, 27, "userId")
        }
        Message::ClassAStatic(name, data, voyage) => {
            if let Some(imo) = data.imo {
                f.number("imoNumber", Some(f64::from(imo)));
            }
            f.text("callsign", data.call_sign.as_deref());
            f.text("name", name);
            if let Some(ship_type) = data.ship_type {
                f.code("typeOfShip", ship_type);
            }
            f.size(
                data.size,
                [
                    "length",
                    "beam",
                    "positionReferenceFromStarboard",
                    "positionReferenceFromBow",
                ],
            );
            let eta = voyage.arrival;
            // A date of the bus has a year, and an arrival of AIS has none: only the time is carried.
            if let (Some(hour), Some(minute)) = (eta.hour, eta.minute) {
                f.number(
                    "etaTime",
                    Some(f64::from(hour) * 3600.0 + f64::from(minute) * 60.0),
                );
            }
            f.number("draft", voyage.draught);
            f.text("destination", voyage.destination.as_deref());
            (129_794, 5, "userId")
        }
        Message::NameOnly(name) => {
            f.text("name", Some(name));
            (129_809, 24, "userId")
        }
        Message::ClassBStatic(data) => {
            if let Some(ship_type) = data.ship_type {
                f.code("typeOfShip", ship_type);
            }
            f.text("callsign", data.call_sign.as_deref());
            match data.size {
                Some(Size::MotherShip(ship)) => f.code("mothershipUserId", ship),
                size => f.size(
                    size,
                    [
                        "length",
                        "beam",
                        "positionReferenceFromStarboard",
                        "positionReferenceFromBow",
                    ],
                ),
            }
            (129_810, 24, "userId")
        }
        Message::Safety(to, ref text) => {
            f.text("safetyRelatedText", Some(text));
            match to {
                Some(to) => {
                    f.code("destinationId", to);
                    f.set("sequenceNumber", Value::Number(0.0));
                    (129_801, 12, "sourceId")
                }
                None => (129_802, 14, "sourceId"),
            }
        }
    };
    f.code("messageId", message_type);
    f.code("repeatIndicator", 0_u8);
    f.code(sender, mmsi);
    // Received on channel A: it is not the own transponder's.
    f.code("aisTransceiverInformation", 0_u8);
    neutral(of, &mut f);
    let mut data = encode(definitions(of).first()?, &f.0).ok()?;
    if of == 129_041 && unfixed {
        // Byte 13 holds the accuracy, RAIM and the time stamp.
        let byte = data.get_mut(13)?;
        *byte = (*byte & 0x03) | (60 << 2);
    }
    // The database gives no priority for some; 6 is that of the AIS static messages.
    let priority = pgn::lookup(of)
        .first()
        .and_then(|row| row.priority)
        .unwrap_or(6);
    Some(OutputMessage {
        pgn: of,
        priority,
        data,
    })
}
