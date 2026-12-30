//! One received line to what the store is told (SPEC-0051, SPEC-0066, SPEC-0069). Pure: no I/O, no clock, never panics.

use std::time::Duration;

use crate::nmea0183::parse::Alr;
use engine_api::CallNews;
use engine_api::CourseReport as CourseStatement;
use engine_api::DatumReport;
use engine_api::FaultReport;
use engine_api::MobReport;
use engine_api::Priority;
use engine_api::RouteReport;
use engine_api::{Basis, Content, Context, Monotonic, Record, SourceId, Statement};
use engine_api::{DeviceReport, DeviceSays};
use geodesy::Angle;

use crate::mapping::ais::{Said, is_ais, said, said_n2k};
use crate::mapping::assigned::{self, Assignment};
use crate::mapping::dsc::said_n2k as said_n2k_call;
use crate::mapping::fix::Measuring;
use crate::mapping::n2k::{ADDRESS_CLAIM, Mapper, OwnDevice, fills_paths};
use crate::mapping::statement::{carried, carried_n2k, statements};
use crate::mapping::{Entry, Origin, course, dsc, source};
use crate::n2k::Message;
use crate::n2k::fast::{FastPacketAssembler, Limits, Reassembled};
use crate::n2k::pgn::is_fast;
use crate::n2k::stream::{GatewayFormat, GatewayReader};
use crate::n2k::typed::{Typed, typed};
use crate::n2k::wrapped::{Wrapped, parse_wrapped};
use crate::nmea0183::dsc::{CallEvent, DscAssembler};
use crate::nmea0183::message::{AisAssembler, Assembled, RouteAssembler};
use crate::nmea0183::parse::{RouteMode, Sentence, WaypointId, parse};
use crate::nmea0183::tag;
use crate::nmea0183::{ais, assemble};
use engine_api::StatusReport;

mod alerts;
mod maker;
mod radar;
pub mod senders;
mod sky;

/// The NMEA 2000 DSC call message (SPEC-0164).
const DSC: u32 = 129_808;
/// The NMEA 2000 datum message.
const DATUM: u32 = 129_044;
/// The NMEA 2000 satellites message.
const SATELLITES: u32 = 129_540;
/// The J1939 message that lists fault codes (SPEC-0196).
const FAULT_CODES: u32 = 65_226;
/// The NMEA 2000 tracked target message.
const TRACKED_TARGET: u32 = 128_520;

/// Why a line gave no entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    /// The bytes are not UTF-8.
    NotText,
    /// The tag block is unterminated, the checksum is wrong or the sentence is malformed.
    Invalid,
    /// A well-formed sentence of a type that is not decoded.
    Unsupported,
    /// A decoded sentence that fills no path (no rows, or every field absent).
    NoValues,
}

/// The statements of one line that arrived on `origin`, never empty when `Ok`. It keeps nothing, so a
/// message of several sentences is not read: see [`Sentences`].
pub fn receive(line: &[u8], origin: &Origin) -> Result<Vec<Statement>, Rejection> {
    let sentence = sentence(line)?;
    values(&sentence, origin, &[]).map(|entries| statements(entries, carried(&sentence)))
}

/// The sentence of one line, if it is of a type that is decoded.
fn sentence(line: &[u8]) -> Result<Sentence, Rejection> {
    let text = std::str::from_utf8(line).map_err(|_| Rejection::NotText)?;
    let split = tag::split(text).map_err(|_| Rejection::Invalid)?;
    match parse(split.sentence) {
        Ok(Sentence::Unsupported(_)) => Err(Rejection::Unsupported),
        Ok(sentence) => Ok(sentence),
        Err(_) => Err(Rejection::Invalid),
    }
}

fn values(
    sentence: &Sentence,
    origin: &Origin,
    assigned: &[Assignment],
) -> Result<Vec<Entry>, Rejection> {
    let entries = assigned::entries(sentence, origin, assigned);
    if entries.is_empty() {
        return Err(Rejection::NoValues);
    }
    Ok(entries)
}

/// What one line gave.
#[derive(Debug, Clone, PartialEq)]
pub enum Received {
    /// Values for the store, never none.
    Values(Vec<Statement>),
    /// A whole AIS message, from this source.
    Ais(SourceId, Said),
    /// What this sender, a connection and a talker, says about the course it is steering (SPEC-0069).
    Course(SourceId, Box<CourseStatement>),
    /// A DSC call from the bus, with the device that sent it.
    BusCall(SourceId, CallNews),
    /// What came of a DSC or DSE sentence (SPEC-0109), never none.
    Calls(Vec<CallNews>),
    /// A man overboard notification (SPEC-0114).
    Mob(MobReport),
    /// The datum a sender says its positions are in (SPEC-0126).
    Datum(DatumReport),
    /// The status words of an engine or its transmission (SPEC-0112), with what the same message
    /// gives the store, which may be nothing.
    Status {
        /// The device, as the names of its sources start.
        device: String,
        /// What it says.
        report: StatusReport,
        /// Values for the store.
        entries: Vec<Statement>,
    },
    /// The fault codes of an engine or its transmission (SPEC-0196).
    Faults {
        /// The device, as the names of its sources start.
        device: String,
        /// What it lists.
        report: FaultReport,
    },
    /// What a device says of one of its alerts (SPEC-0111).
    Alert(Box<DeviceReport>),
    /// The alerts a device lists as its own (SPEC-0180), never none.
    AlertList(Vec<DeviceReport>),
    /// What a sender says of its routes (SPEC-0069).
    Route(SourceId, RouteReport),
    /// A sentence of an AIS message that needs more of them.
    Waiting,
    /// A gateway line that completes no message, or an address claim that changes nothing.
    Incomplete,
    /// An address claim renamed a device (SPEC-0081): the sources whose names start like these are
    /// nobody's now.
    Withdraw(Vec<String>),
}

impl Received {
    /// What it says, as statements (SPEC-0162). `connection` names the source of what does not name
    /// its own.
    pub fn into_statements(self, connection: &SourceId) -> Vec<Statement> {
        match self {
            Self::Values(statements) => statements,
            Self::Ais(source, Said::Target { mmsi, report }) => {
                let name = format!("urn:mrn:imo:mmsi:{mmsi:09}");
                let subject = Context::Other(name.into());
                vec![record(source, subject, Record::Station { mmsi, report })]
            }
            Self::Ais(source, Said::OwnMmsi(mmsi)) => vec![own(source, Record::OwnMmsi(mmsi))],
            Self::Course(sender, report) => {
                let source = report.source.clone();
                vec![own(source, Record::Course { sender, report })]
            }
            Self::Calls(news) => news
                .into_iter()
                .map(|news| own(connection.clone(), Record::Call(Box::new(news))))
                .collect(),
            Self::BusCall(source, news) => vec![own(source, Record::Call(Box::new(news)))],
            Self::Mob(report) => vec![own(connection.clone(), Record::ManOverboard(report))],
            Self::Datum(report) => vec![own(report.source.clone(), Record::Datum(report))],
            Self::Faults { device, report } => {
                let source = SourceId::new(&device);
                vec![own(source, Record::EngineFaults { device, report })]
            }
            Self::Status {
                device,
                report,
                mut entries,
            } => {
                let source = SourceId::new(&device);
                entries.push(own(source, Record::EngineStatus { device, report }));
                entries
            }
            Self::Route(source, report) => vec![own(source, Record::Route(report))],
            Self::Alert(report) => {
                let source = SourceId::new(&report.device);
                vec![own(source, Record::DeviceAlert(report))]
            }
            Self::AlertList(reports) => reports
                .into_iter()
                .map(|report| {
                    let source = SourceId::new(&report.device);
                    own(source, Record::DeviceAlert(Box::new(report)))
                })
                .collect(),
            Self::Ais(_, Said::Nothing) | Self::Waiting | Self::Incomplete | Self::Withdraw(_) => {
                Vec::new()
            }
        }
    }
}

/// The lines of one NMEA 0183 connection: it joins the sentences of an AIS message (SPEC-0066), and
/// must not see those of another connection.
#[derive(Debug)]
pub struct Sentences {
    origin: Origin,
    ais: AisAssembler,
    measuring: Measuring,
    assigned: Vec<Assignment>,
    carried: Box<Carried>,
    calls: DscAssembler,
    alert_texts: alerts::Pairs,
    parts: sky::Parts,
    routes: RouteAssembler,
    quality: maker::Quality,
}

impl Sentences {
    /// Says which device of the bus the engine is, for what sentences carry of it (SPEC-0190).
    pub fn set_own(&mut self, own: &OwnDevice) {
        self.carried.mapper.set_own(own);
    }

    /// The receiver of one connection.
    pub fn new(origin: Origin) -> Self {
        Self::with_assigned(origin, Vec::new())
    }

    /// The receiver of one connection whose user said what some transducers measure (SPEC-0075).
    pub fn with_assigned(origin: Origin, assigned: Vec<Assignment>) -> Self {
        Self {
            assigned,
            measuring: Measuring::new(),
            carried: Box::new(Carried::new(origin.clone())),
            origin,
            ais: AisAssembler::new(assemble::Limits::default()),
            calls: DscAssembler::new(assemble::Limits::default()),
            alert_texts: alerts::Pairs::default(),
            parts: sky::Parts::default(),
            routes: RouteAssembler::new(assemble::Limits::default()),
            quality: maker::Quality::default(),
        }
    }

    /// What one line read at `at` gives. A sentence that no message was waiting for is invalid, and so
    /// is a message that does not decode.
    pub fn receive(&mut self, at: Duration, line: &[u8]) -> Result<Received, Rejection> {
        if let Some(wrapped) = std::str::from_utf8(line)
            .ok()
            .and_then(|text| tag::split(text).ok())
            .and_then(|split| parse_wrapped(split.sentence))
        {
            let wrapped = wrapped.map_err(|_| Rejection::Invalid)?;
            return self.carried.receive(at, wrapped);
        }
        let part = match sentence(line)? {
            Sentence::Vdm(part) => part,
            Sentence::Dsc(call) => return Ok(told_of(self.calls.push_call(at, call))),
            Sentence::Dse(expansion) => {
                return Ok(told_of(self.calls.push_expansion(at, expansion)));
            }
            Sentence::Alr(alr) => return device_alert(&alr, &self.origin),
            Sentence::Wpl(wpl) => {
                let source = source(&self.origin, wpl.talker.as_str(), "RTE");
                let named = wpl.name.as_ref().map(|name| name.as_str().to_owned());
                let (Some(name), Some(position)) = (named, wpl.position) else {
                    return Err(Rejection::NoValues);
                };
                return Ok(Received::Route(
                    source,
                    RouteReport::Waypoint { name, position },
                ));
            }
            Sentence::Rte(part) => {
                let source = source(&self.origin, part.talker.as_str(), "RTE");
                return match self.routes.push(at, part) {
                    Assembled::Complete(route) => Ok(Received::Route(
                        source,
                        RouteReport::Route {
                            name: route.route_id.map(|id| id.as_str().to_owned()),
                            active: route.mode == Some(RouteMode::Working),
                            points: names(&route.waypoints),
                        },
                    )),
                    Assembled::Pending => Ok(Received::Waiting),
                    Assembled::Inconsistent | Assembled::Rejected(_) => Err(Rejection::Invalid),
                };
            }
            Sentence::R00(active) => {
                let source = source(&self.origin, active.talker.as_str(), "RTE");
                return Ok(Received::Route(
                    source,
                    RouteReport::Route {
                        name: None,
                        active: true,
                        points: names(&active.waypoints),
                    },
                ));
            }
            Sentence::Gsv(gsv) => {
                let source = source(&self.origin, gsv.talker.as_str(), "GSV");
                return match self.parts.satellites(at, gsv) {
                    sky::Part::Whole(report) => Ok(said_of(source, Record::Sky(report))),
                    sky::Part::Waiting => Ok(Received::Waiting),
                    sky::Part::Invalid => Err(Rejection::Invalid),
                };
            }
            Sentence::Ttm(ttm) => {
                let source = source(&self.origin, ttm.talker.as_str(), "TTM");
                let report = radar::track(&ttm).ok_or(Rejection::NoValues)?;
                return Ok(said_of(source, Record::Radar(Box::new(report))));
            }
            Sentence::Tll(tll) => {
                let source = source(&self.origin, tll.talker.as_str(), "TLL");
                let report = radar::position(&tll).ok_or(Rejection::NoValues)?;
                return Ok(said_of(source, Record::Radar(Box::new(report))));
            }
            Sentence::Tlb(tlb) => {
                let source = source(&self.origin, tlb.talker.as_str(), "TLB");
                let report = radar::names(&tlb).ok_or(Rejection::NoValues)?;
                return Ok(said_of(source, Record::Radar(Box::new(report))));
            }
            Sentence::Txt(txt) => {
                let source = source(&self.origin, txt.talker.as_str(), "TXT");
                return match self.parts.text(at, txt) {
                    sky::Part::Whole(Some(text)) => Ok(said_of(source, Record::ReceiverText(text))),
                    sky::Part::Whole(None) => Err(Rejection::NoValues),
                    sky::Part::Waiting => Ok(Received::Waiting),
                    sky::Part::Invalid => Err(Rejection::Invalid),
                };
            }
            Sentence::Gsa(gsa) => {
                let source = source(&self.origin, gsa.talker.as_str(), "GSA");
                let used: Vec<Statement> = sky::used(&gsa)
                    .into_iter()
                    .map(|report| own(source.clone(), Record::Sky(report)))
                    .collect();
                let other = Sentence::Gsa(gsa);
                return match self.values(at, &other) {
                    Ok(Received::Values(mut said)) => {
                        said.extend(used);
                        Ok(Received::Values(said))
                    }
                    values => values,
                };
            }
            Sentence::Alf(alf) => return self.alert_texts.alf(at, &alf, &self.origin),
            Sentence::Alc(alc) => return alerts::alc(&alc, &self.origin),
            Sentence::Ala(ala) => return alerts::ala(&ala, &self.origin),
            other @ (Sentence::Dtm(_) | Sentence::Pgrmm(_)) => {
                return sentence_datum(&other, &self.origin);
            }
            other => {
                return match course::statement(&other, &self.origin) {
                    Some((sender, statement)) => Ok(Received::Course(sender, Box::new(statement))),
                    None => self.values(at, &other),
                };
            }
        };
        let frame = match self.ais.push(at, part) {
            Assembled::Complete(frame) => frame,
            Assembled::Pending => return Ok(Received::Waiting),
            Assembled::Rejected(_) | Assembled::Inconsistent => return Err(Rejection::Invalid),
        };
        let message = ais::decode(&frame.bits).map_err(|_| Rejection::Invalid)?;
        let sentence_type = if frame.own { "VDO" } else { "VDM" };
        Ok(Received::Ais(
            source(&self.origin, frame.talker.as_str(), sentence_type),
            said(&message, frame.own, frame.talker),
        ))
    }

    /// The values of a sentence, as the store is told them.
    fn values(&mut self, at: Duration, sentence: &Sentence) -> Result<Received, Rejection> {
        // A quality fills no path of its own, so it is noted before the values are asked for.
        self.quality.hear(at, sentence);
        values(sentence, &self.origin, &self.assigned).map(|entries| {
            let heard: Vec<SourceId> = entries.iter().map(|e| e.source.clone()).collect();
            let entries = self.measuring.apply(at, sentence, entries);
            let entries = self.quality.apply(at, sentence, entries);
            let mut said = statements(entries, carried(sentence));
            // What is taken back from another source did not come with this time.
            for statement in said.iter_mut().filter(|s| !heard.contains(&s.source)) {
                statement.valid = None;
            }
            Received::Values(said)
        })
    }

    /// Gives up the messages that have waited too long for their next sentence. Returns the calls
    /// whose expansion did not come.
    pub fn expire(&mut self, at: Duration) -> Vec<CallNews> {
        self.ais.expire(at);
        self.routes.expire(at);
        dsc::news(self.calls.expire(at))
    }

    /// Messages given up because a sentence was missing.
    pub fn incomplete(&self) -> u64 {
        let counters = self.ais.counters();
        [
            counters.expired,
            counters.replaced,
            counters.evicted,
            counters.broken,
        ]
        .into_iter()
        .fold(0, u64::saturating_add)
    }
}

fn names(waypoints: &[WaypointId]) -> Vec<String> {
    waypoints.iter().map(|w| w.as_str().to_owned()).collect()
}

fn record(source: SourceId, subject: Context, record: Record) -> Statement {
    Statement {
        subject,
        content: Content::Record(Box::new(record)),
        source,
        basis: Basis::Measured,
        valid: None,
    }
}

/// A record of the own vessel.
fn own(source: SourceId, said: Record) -> Statement {
    record(source, Context::SelfVessel, said)
}

/// A line that says one record and no value.
fn said_of(source: SourceId, said: Record) -> Received {
    Received::Values(vec![own(source, said)])
}

fn told_of(events: Vec<CallEvent>) -> Received {
    let news = dsc::news(events);
    if news.is_empty() {
        Received::Incomplete
    } else {
        Received::Calls(news)
    }
}

/// What an ALR says of an alarm (SPEC-0111). One with no number or condition says nothing.
fn device_alert(alr: &Alr, origin: &Origin) -> Result<Received, Rejection> {
    let (Some(number), Some(exceeded)) = (alr.alarm, alr.threshold_exceeded) else {
        return Err(Rejection::NoValues);
    };
    let says = if exceeded {
        DeviceSays::Active {
            // It states no priority.
            priority: Priority::Alarm,
            text: alr.text.clone(),
            acknowledged: alr.acknowledged == Some(true),
        }
    } else {
        DeviceSays::Over
    };
    let device = source(origin, alr.talker.as_str(), "").as_str().to_owned();
    Ok(Received::Alert(Box::new(DeviceReport {
        device,
        about: "alr".to_owned(),
        number: u32::from(number),
        says,
    })))
}

/// The datum a DTM or a PGRMM names (SPEC-0126). One that names none says nothing.
fn sentence_datum(sentence: &Sentence, origin: &Origin) -> Result<Received, Rejection> {
    let (name, latitude, longitude, altitude) = match sentence {
        Sentence::Dtm(dtm) => (
            &dtm.local_datum,
            dtm.latitude_offset,
            dtm.longitude_offset,
            dtm.altitude_offset,
        ),
        Sentence::Pgrmm(pgrmm) => (&pgrmm.datum, None, None, None),
        _ => return Err(Rejection::NoValues),
    };
    let name = name.clone().ok_or(Rejection::NoValues)?;
    Ok(Received::Datum(DatumReport {
        source: source(origin, sentence.talker(), sentence.sentence_type()),
        name,
        latitude_offset: latitude.map(Angle::radians),
        longitude_offset: longitude.map(Angle::radians),
        altitude_offset: altitude,
    }))
}

/// The lines of one NMEA 2000 gateway connection (SPEC-0065).
#[derive(Debug)]
pub struct Gateway {
    reader: GatewayReader,
    mapper: Mapper,
}

impl Gateway {
    /// The receiver of one connection whose lines have this format.
    pub fn new(origin: Origin, format: GatewayFormat) -> Self {
        Self {
            reader: GatewayReader::new(format, Limits::default(), is_fast),
            mapper: Mapper::new(origin),
        }
    }

    /// The receiver of one interface of a `candump` log (SPEC-0087, criterion 14).
    #[must_use]
    pub fn with_interface(mut self, interface: &str) -> Self {
        self.reader = self.reader.with_interface(interface);
        self
    }

    /// Says which device of the bus the engine is, whose messages are not input (SPEC-0190).
    pub fn set_own(&mut self, own: &OwnDevice) {
        self.mapper.set_own(own);
    }

    /// The devices of the bus that have said what they are.
    pub fn devices(&self) -> impl Iterator<Item = engine_api::BusDevice> + '_ {
        self.mapper.devices()
    }

    /// What one line read at `at` gives.
    pub fn receive(&mut self, at: Duration, line: &[u8]) -> Result<Received, Rejection> {
        let before = self.reader.counters();
        let Some(message) = self.reader.line(at, line) else {
            let after = self.reader.counters();
            return if after.not_text > before.not_text {
                Err(Rejection::NotText)
            } else if (after.invalid, after.not_this_format, after.too_long)
                != (before.invalid, before.not_this_format, before.too_long)
            {
                Err(Rejection::Invalid)
            } else {
                Ok(Received::Incomplete)
            };
        };
        told(&mut self.mapper, at, message)
    }
}

/// What a whole NMEA 2000 message read at `at` gives.
fn told(mapper: &mut Mapper, at: Duration, message: Message) -> Result<Received, Rejection> {
    // What the engine itself said, heard on any connection (SPEC-0190).
    if mapper.is_own(&message) {
        return Ok(Received::Incomplete);
    }
    if message.pgn == ADDRESS_CLAIM {
        let gone = mapper.claim(&message);
        return Ok(if gone.is_empty() {
            Received::Incomplete
        } else {
            Received::Withdraw(gone)
        });
    }
    mapper.product(&message);
    if is_ais(message.pgn) {
        let said = said_n2k(&message).ok_or(Rejection::NoValues)?;
        return Ok(Received::Ais(mapper.source(&message), said));
    }
    if message.pgn == DSC {
        let news = said_n2k_call(&message).ok_or(Rejection::NoValues)?;
        return Ok(Received::BusCall(mapper.source(&message), news));
    }
    if message.pgn == TRACKED_TARGET {
        let report = radar::track_2000(&message.data).ok_or(Rejection::NoValues)?;
        return Ok(said_of(
            mapper.source(&message),
            Record::Radar(Box::new(report)),
        ));
    }
    if message.pgn == SATELLITES {
        let report = sky::in_view_2000(&message.data).ok_or(Rejection::NoValues)?;
        return Ok(said_of(mapper.source(&message), Record::Sky(report)));
    }
    if message.pgn == DATUM {
        return message_datum(mapper, &message);
    }
    let at = Monotonic::from_nanos(u64::try_from(at.as_nanos()).unwrap_or(u64::MAX));
    if let Some((sender, statement)) = mapper.course(&message, at) {
        return Ok(Received::Course(sender, Box::new(statement)));
    }
    if let Some(report) = mapper.device_alert(&message) {
        return Ok(Received::Alert(Box::new(report)));
    }
    if let Some(report) = Mapper::man_overboard(&message) {
        return Ok(Received::Mob(report));
    }

    if message.pgn == FAULT_CODES {
        let (device, report) = mapper.faults(&message).ok_or(Rejection::NoValues)?;
        return Ok(Received::Faults { device, report });
    }
    if let Some((device, report)) = mapper.status(&message) {
        let entries = mapper.entries(&message, at);
        let entries = statements(entries, carried_n2k(message.pgn, &message.data));
        return Ok(Received::Status {
            device,
            report,
            entries,
        });
    }
    if !fills_paths(message.pgn) {
        return Err(Rejection::Unsupported);
    }
    let entries = mapper.entries(&message, at);
    if entries.is_empty() {
        return Err(Rejection::NoValues);
    }
    let carried = carried_n2k(message.pgn, &message.data);
    Ok(Received::Values(statements(entries, carried)))
}

/// The datum a 129044 names (SPEC-0126). One that names none says nothing.
fn message_datum(mapper: &Mapper, message: &Message) -> Result<Received, Rejection> {
    let Some(Typed::Datum(datum)) = typed(message.pgn, &message.data) else {
        return Err(Rejection::NoValues);
    };
    // Without the padding of the field, which may be spaces; nothing but padding names nothing.
    let name = datum.local_datum.as_deref().map(str::trim);
    let name = name
        .filter(|name| !name.is_empty())
        .ok_or(Rejection::NoValues)?;
    Ok(Received::Datum(DatumReport {
        source: mapper.source(message),
        name: name.to_owned(),
        latitude_offset: datum.delta_latitude.map(Angle::radians),
        longitude_offset: datum.delta_longitude.map(Angle::radians),
        altitude_offset: datum.delta_altitude,
    }))
}

/// The NMEA 2000 traffic that sentences of an NMEA 0183 connection carry (SPEC-0094).
#[derive(Debug)]
struct Carried {
    assembler: FastPacketAssembler,
    mapper: Mapper,
}

impl Carried {
    fn new(origin: Origin) -> Self {
        Self {
            assembler: FastPacketAssembler::new(Limits::default(), is_fast),
            mapper: Mapper::new(origin),
        }
    }

    fn receive(&mut self, at: Duration, wrapped: Wrapped) -> Result<Received, Rejection> {
        let message = match wrapped {
            Wrapped::Message(message) => message,
            Wrapped::Transmitted => return Ok(Received::Incomplete),
            Wrapped::Frame(frame) => match self.assembler.push(at, frame) {
                Reassembled::Message(message) => message,
                Reassembled::Pending | Reassembled::Rejected(_) => return Ok(Received::Incomplete),
            },
        };
        told(&mut self.mapper, at, message)
    }
}

#[cfg(test)]
mod tests;
