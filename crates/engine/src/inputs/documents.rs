//! Connection documents (SPEC-0077): one file for each connection in the data directory, what they
//! read to, and which of them are in force as the files change. Only [`read_directory`] does I/O.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use config::document::{Document, DocumentType, Field, TableField};
use config::reference::Doc;
use config::{Kind as Holds, Literal};
use engine_api::{Bearings, Carries, OutputChoice, OutputRefused};
use ingest::mapping::assigned::{Assignment, MAX_ASSIGNED};
use ingest::n2k::stream::GatewayFormat;
use toml_edit::{Array, DocumentMut, Item};
use transport::tcp::server::{Allowlist, DEFAULT_LIMIT, parse_allowlist};

use super::course_output::{CourseBearings, CourseSentence};
use ingest::output::{AlertFormat, Protocol, RelayKind};

/// The folder of the documents in the data directory.
pub const DIRECTORY: &str = "connections";

/// The most documents.
pub const MAX_DOCUMENTS: usize = 64;

/// The largest document, in bytes.
const MAX_BYTES: u64 = 64 * 1024;

/// The longest id of a connection.
const MAX_ID: usize = 32;

/// How the speed of a serial port is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Baud {
    /// This speed.
    Fixed(u32),
    /// Detected.
    Auto,
}

/// Where a connection's bytes come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A TCP server to connect to, `host:port`.
    Tcp(String),
    /// A UDP address to listen on, `address:port`.
    Udp(String),
    /// A serial port.
    Serial(String, Baud),
    /// A log file to replay.
    Log(PathBuf),
    /// A TCP server of its own: its port and who may connect.
    Listen(u16, Allowlist),
    /// A Linux CAN interface (SPEC-0117).
    SocketCan(String),
}

/// One connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    /// The name of its file, which its sources are called by.
    pub id: String,
    /// What the crew calls it.
    pub label: String,
    /// Lower is preferred.
    pub priority: u16,
    /// Whether it is to be opened.
    pub enabled: bool,
    /// Its kind and address.
    pub kind: Kind,
    /// The gateway whose NMEA 2000 lines it carries; `None` for NMEA 0183.
    pub format: Option<GatewayFormat>,
    /// The one interface of a `candump` log that is read (SPEC-0087).
    pub interface: Option<String>,
    /// How late its data is known to be (SPEC-0074); zero for most.
    pub late: Duration,
    /// A line that says its time is as late as that says (SPEC-0372).
    pub late_from_tags: bool,
    /// What the user says its transducers measure (SPEC-0075).
    pub transducers: Vec<Assignment>,
    /// The sentences of the active course to write to it; none for most (SPEC-0147).
    pub course_output: Vec<CourseSentence>,
    /// The reference of the bearings written with it (SPEC-0170).
    pub course_bearings: CourseBearings,
    /// Where a UDP connection sends them (SPEC-0157).
    pub send_to: Option<SocketAddr>,
    /// The measured values of other connections to write to it (SPEC-0160).
    pub relay: Vec<RelayKind>,
    /// A CAN interface on an engine's own bus (SPEC-0252).
    pub engine_bus: bool,
    /// What the engine's alerts are written to it as; none for most (SPEC-0189).
    pub alert_output: Vec<AlertFormat>,
}

impl Connection {
    /// What can be written to it (SPEC-0147, SPEC-0152, SPEC-0157).
    pub fn carries(&self) -> Carries {
        let messages = takes_messages(self.format);
        let cable = matches!(self.kind, Kind::Tcp(_) | Kind::Serial(..));
        let network = matches!(self.kind, Kind::Udp(_) if self.send_to.is_some())
            || matches!(self.kind, Kind::Listen(..));
        match self.format {
            None if cable || network => Carries::Sentences,
            _ if messages && cable => Carries::Messages,
            _ => Carries::Nothing,
        }
    }

    /// The names this connection's sources take: its id, or one for each place of a server.
    pub fn names(&self) -> Vec<String> {
        match self.kind {
            Kind::Listen(..) => (1..=DEFAULT_LIMIT)
                .map(|place| format!("{}-{place}", self.id))
                .collect(),
            _ => vec![self.id.clone()],
        }
    }
}

// --- The fields ---------------------------------------------------------------------------------

fn interface(text: &str) -> bool {
    (1..=15).contains(&text.len()) && !text.chars().any(char::is_whitespace)
}

pub(crate) fn label(text: &str) -> bool {
    (1..=64).contains(&text.chars().count())
}

fn host(text: &str) -> bool {
    !text.is_empty() && !text.contains(char::is_whitespace)
}

fn filled(text: &str) -> bool {
    !text.is_empty()
}

fn any(_: &str) -> bool {
    true
}

fn letter(text: &str) -> bool {
    text.chars().count() == 1
}

fn course_sentence(text: &str) -> bool {
    CourseSentence::named(text).is_some()
}

fn bearings_reference(text: &str) -> bool {
    CourseBearings::named(text).is_some()
}

fn relay_kind(text: &str) -> bool {
    RelayKind::named(text).is_some()
}

fn alert_format(text: &str) -> bool {
    AlertFormat::named(text).is_some()
}

/// An IP address and a port that can be sent to.
fn destination(text: &str) -> Option<SocketAddr> {
    text.parse::<SocketAddr>().ok().filter(|to| to.port() != 0)
}

fn destined(text: &str) -> bool {
    destination(text).is_some()
}

fn address(text: &str) -> bool {
    !text.contains(',') && parse_allowlist(text).is_ok_and(|list| !list.is_empty())
}

/// A field that need not be there and has no default.
pub(crate) const fn field(
    name: &'static str,
    kind: Holds,
    description: &'static str,
    doc: Doc,
) -> Field {
    Field {
        name,
        kind,
        required: false,
        default: None,
        description,
        doc,
    }
}

pub(crate) const fn required(
    name: &'static str,
    kind: Holds,
    description: &'static str,
    doc: Doc,
) -> Field {
    Field {
        required: true,
        ..field(name, kind, description, doc)
    }
}

pub(crate) const fn or(default: Literal, field: Field) -> Field {
    Field {
        default: Some(default),
        ..field
    }
}

pub(crate) const fn text(pattern: &'static str, check: fn(&str) -> bool) -> Holds {
    Holds::Text { pattern, check }
}

/// What a connection document is made of.
pub const DOCUMENT: DocumentType = DocumentType {
    title: "connection",
    fields: &[
        field("name", text("^.{1,64}$", label), "What the crew calls it.", Doc::new("connection", "Shown for the connection; its sources are called by the file name, not by this.").absent("the name of the file")),
        required(
            "kind",
            Holds::Choice(&["tcp", "udp", "serial", "log", "listen", "socketcan"]),
            "How it is reached.", Doc::new("connection", "Decides which of the other fields say where the bytes come from.").related(&["host", "port", "path", "file"])),
        or(
            Literal::Bool(true),
            field("enabled", Holds::Bool, "Whether it is opened.", Doc::new("connection", "A connection that is off is not opened.")),
        ),
        or(
            Literal::Integer(100),
            field(
                "priority",
                Holds::Integer { min: 1, max: 1000 },
                "Lower is preferred.", Doc::new("connection", "When several connections give the same value, one that is not late is used before a late one, then the one with the lowest number.")),
        ),
        or(
            Literal::Text("nmea0183"),
            field(
                "format",
                Holds::Choice(&[
                    "nmea0183",
                    "ydraw",
                    "actisense",
                    "ikonvert",
                    "candump",
                    "actisense-binary",
                ]),
                "What the lines or frames that arrive are.", Doc::new("connection", "Says how the lines or frames that arrive are decoded, and so what can be written back. nmea0183 is sentences; ydraw, actisense and ikonvert are the NMEA 2000 lines of a gateway; candump is a log; actisense-binary is Actisense's binary frames.").related(&["course_output", "alert_output"])),
        ),
        field(
            "interface",
            text("^\\S{1,15}$", interface),
            "The CAN interface of socketcan, or the one interface of a candump log to read.", Doc::new("address", "Names the CAN interface for socketcan, or picks one interface of a candump log. All interfaces of a log are read when it is not stated.").absent("every interface of a candump log").related(&["kind", "format"])),
        or(
            Literal::Integer(0),
            field(
                "late",
                Holds::Integer { min: 0, max: 600 },
                "How many seconds late its data is known to be.", Doc::new("connection", "Tells the engine that this data is old when it arrives, so that its age is right. A connection with any lateness ranks after every one with none, whatever the priority. Larger counts its data as older.")),
        ),
        or(
            Literal::Bool(false),
            field(
                "late_from_tags",
                Holds::Bool,
                "Whether the time in a line's tag block says how late it is.", Doc::new("connection", "For a feed that puts its own time before each sentence. Once satellite time has confirmed the date, such a line is as old as that time says, instead of the late figure. Turn it on only for a sender whose clock is right. The connection ranks after every live one.").related(&["late"])),
        ),
        field(
            "host",
            text("^\\S+$", host),
            "tcp: the host to connect to; udp: the address to listen on.", Doc::new("address", "Where tcp connects to, or the local address that udp listens on.").absent("needed for tcp and udp").related(&["kind", "port"])),
        field(
            "port",
            Holds::Integer { min: 1, max: 65535 },
            "tcp, udp, listen: the port.", Doc::new("address", "The port of tcp, udp and listen connections.").absent("needed for tcp, udp and listen").related(&["host"])),
        field(
            "send_to",
            text("^\\S+:[0-9]{1,5}$", destined),
            "udp: the IP address and port that the outputs are sent to.", Doc::new("address", "Where a udp connection sends what course_output, relay and alert_output write. It may be a host, or a broadcast or multicast address.").absent("nothing is sent over udp").related(&["course_output", "relay", "alert_output"])),
        field("path", text("^.+$", filled), "serial: the port.", Doc::new("address", "The serial port to open.").absent("needed for serial").related(&["speed"])),
        field(
            "speed",
            Holds::Integer {
                min: 1,
                max: u32::MAX as i64,
            },
            "serial: bits per second; detected when absent.", Doc::new("address", "The speed of the serial port.").absent("it is detected").related(&["path"])),
        field("file", text("^.+$", filled), "log: the file to replay.", Doc::new("address", "The log that is replayed.").absent("needed for log")),
        field(
            "allow",
            Holds::List {
                pattern: "^[^,]+$",
                check: address,
                max: 64,
            },
            "listen: the addresses and ranges that may connect.", Doc::new("address", "Which computers may connect to a listen connection.").absent("needed for listen").related(&["port"])),
        field(
            "engine_bus",
            Holds::Bool,
            "socketcan: whether the interface is an engine's own bus.",
            Doc::new(
                "address",
                "On, the interface is read as an engine's own bus and nothing is written to it, so \
                 course_output, relay and alert_output are refused here. An NMEA 2000 connection asks \
                 for its engine values with the relay kind engine.",
            )
            .usual(Literal::Bool(false))
            .related(&["kind", "relay"]),
        ),
        field(
            "course_output",
            Holds::List {
                pattern: "^(apb|rmb|xte|bod|bearing|waypoint|navigation|route)$",
                check: course_sentence,
                max: 16,
            },
            "What of the active course to write to it.", Doc::new("output", "Writes the active course to this connection, so that an autopilot or display can follow it. Off unless listed. It applies to tcp, serial, udp, listen and socketcan. Sentences take sentence names; socketcan, and format actisense-binary or ydraw on tcp and serial, take xte, navigation and route.").absent("nothing of the course is written").related(&["course_bearings", "send_to"])),
        field(
            "course_bearings",
            text("^(magnetic|true)$", bearings_reference),
            "with course_output: the reference of the bearings that can say only one; magnetic when absent.", Doc::new("output", "Chooses magnetic or true for the written sentences that can carry only one reference.").usual(Literal::Text("magnetic")).related(&["course_output"])),
        field(
            "relay",
            Holds::List {
                pattern: "^(position|cog-sog|heading|depth|speed|wind|water-temperature|rudder|engine)$",
                check: relay_kind,
                max: 16,
            },
            "Measured values of other connections to pass on to it.", Doc::new("output", "Passes measured values of other connections on to this one. A value is never written back where it came from. It applies to tcp, serial, udp, listen and socketcan; only what the connection can carry is taken. The kind engine passes engine bus values to NMEA 2000 connections.").absent("nothing is passed on").related(&["send_to"])),
        field(
            "alert_output",
            Holds::List {
                pattern: "^(alr|alf|alert)$",
                check: alert_format,
                max: 16,
            },
            "What to write alerts to it as.", Doc::new("output", "Writes the engine's alerts to this connection in these forms. It applies to tcp, serial, udp and listen, not socketcan. alr and alf are sentences; alert needs format actisense-binary on tcp or serial.").absent("no alert is written").related(&["send_to"])),
    ],
    tables: &[TableField {
        name: "transducer",
        fields: &[
            required("type", text("^.$", letter), "The type letter of the group.", Doc::new("transducers", "The type letter of the XDR group that names the transducer.").related(&["transducer.name", "transducer.path"])),
            required(
                "name",
                text("^.*$", any),
                "Its name exactly; it may be empty.", Doc::new("transducers", "The transducer's name as the sentence has it, which may be empty.").related(&["transducer.type", "transducer.path"])),
            required(
                "path",
                text("^.+$", filled),
                "The path of what it measures.", Doc::new("transducers", "What the transducer measures, so that its value is used under that path.").related(&["transducer.type", "transducer.name"])),
        ],
        max: MAX_ASSIGNED,
        single: false,
        description: "What the transducers of XDR sentences measure.",
    }],
};

/// The fields of one kind of connection or another.
const OF_A_KIND: [&str; 8] = [
    "host",
    "port",
    "send_to",
    "path",
    "speed",
    "file",
    "allow",
    "engine_bus",
];

/// What a CAN interface is called where one is opened.
const SOCKETCAN: &str = "socketcan";

// --- Changing one -------------------------------------------------------------------------------

/// The document `text` of the connection `id` with `choice` as its outputs (SPEC-0188). Every other
/// key and every comment stays.
pub fn with_outputs(id: &str, text: &str, choice: &OutputChoice) -> Result<String, OutputRefused> {
    let unreadable = |problems: Vec<String>| OutputRefused::Unreadable(problems.join("; "));
    read(id, text).map_err(unreadable)?;
    let mut document: DocumentMut = text
        .parse()
        .map_err(|error: toml_edit::TomlError| unreadable(vec![error.to_string()]))?;
    set_list(&mut document, "course_output", &choice.course);
    set_list(&mut document, "relay", &choice.relay);
    let bearings = match choice.bearings {
        Bearings::Magnetic => "magnetic",
        Bearings::True => "true",
    };
    if choice.course.is_empty() {
        remove(&mut document, "course_bearings");
    } else if choice.bearings == Bearings::True || document.contains_key("course_bearings") {
        set(&mut document, "course_bearings", bearings.into());
    }
    let new = document.to_string();
    read(id, &new).map_err(|problems| OutputRefused::CannotCarry(problems.join("; ")))?;
    Ok(new)
}

fn set_list(document: &mut DocumentMut, key: &str, names: &[String]) {
    if names.is_empty() {
        remove(document, key);
        return;
    }
    set(
        document,
        key,
        names.iter().map(String::as_str).collect::<Array>().into(),
    );
}

/// Puts `value` at `key`, keeping what is written around the old one.
fn set(document: &mut DocumentMut, key: &str, mut value: toml_edit::Value) {
    let mut inside = Vec::new();
    if let Some(old) = document.get(key).and_then(Item::as_value) {
        *value.decor_mut() = old.decor().clone();
        // A list that was written over several lines may have comments between its names.
        let mut bare = old.clone();
        bare.decor_mut().clear();
        inside = comments(&bare.to_string());
    }
    if !inside.is_empty()
        && let Some(mut name) = document.as_table_mut().key_mut(key)
    {
        let above = name.leaf_decor().prefix().and_then(|raw| raw.as_str());
        let above = above.unwrap_or_default().to_owned();
        name.leaf_decor_mut()
            .set_prefix(format!("{above}{}\n", inside.join("\n")));
    }
    match document.get_mut(key) {
        Some(item) => *item = Item::Value(value),
        None => {
            document.insert(key, Item::Value(value));
        }
    }
}

/// The comments in a piece of a document whose strings hold no `#`.
fn comments(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.find('#').and_then(|at| line.get(at..)))
        .map(|comment| comment.trim_end().to_owned())
        .collect()
}

/// Takes `key` out. The comments above, inside and behind it stay where it was: after the value
/// before it, which every document has.
fn remove(document: &mut DocumentMut, key: &str) {
    let table = document.as_table();
    let above = table
        .key(key)
        .and_then(|name| name.leaf_decor().prefix())
        .and_then(|raw| raw.as_str())
        .unwrap_or_default();
    let item = table.get(key).map(Item::to_string).unwrap_or_default();
    let kept = comments(&format!("{above}\n{item}"));
    let before = table
        .iter()
        .take_while(|(name, _)| *name != key)
        .filter(|(_, item)| item.is_value())
        .last()
        .map(|(name, _)| name.to_owned());
    if document.remove(key).is_none() || kept.is_empty() {
        return;
    }
    if let Some(value) = before
        .and_then(|name| document.get_mut(&name))
        .and_then(Item::as_value_mut)
    {
        let behind = value.decor().suffix().and_then(|raw| raw.as_str());
        let behind = behind.unwrap_or_default().to_owned();
        value
            .decor_mut()
            .set_suffix(format!("{behind}\n{}", kept.join("\n")));
    }
}

/// Writes `choice` into the document of the connection `id` in `data`, and gives its new text.
pub fn write_outputs(
    data: &Path,
    id: &str,
    choice: &OutputChoice,
) -> Result<String, OutputRefused> {
    // Only an id names a file, so that nothing outside the folder is ever written.
    let path = data.join(DIRECTORY).join(format!("{id}.toml"));
    if !is_id(id) || !path.exists() {
        return Err(OutputRefused::NoConnection);
    }
    let text = read_file(&path).map_err(OutputRefused::Unreadable)?;
    let new = with_outputs(id, &text, choice)?;
    replace(&path, &new).map_err(|error| OutputRefused::NotWritten(error.to_string()))?;
    Ok(new)
}

fn is_id(id: &str) -> bool {
    let good = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    (1..=MAX_ID).contains(&id.len()) && id.bytes().all(good)
}

/// Replaces the file at `path` in one step, so that a crash leaves the old text or the new one.
pub fn replace(path: &Path, text: &str) -> io::Result<()> {
    // A link is followed, so that it stays a link.
    let path = std::fs::canonicalize(path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Hidden, so that it is never read as a document.
    let part = path.with_file_name(format!(".{name}.part"));
    let written = File::create(&part).and_then(|mut file| {
        file.set_permissions(std::fs::metadata(&path)?.permissions())?;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    let replaced = written.and_then(|()| std::fs::rename(&part, &path));
    if replaced.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    replaced
}

// --- One document -------------------------------------------------------------------------------

/// The connection that the document with this id describes, or everything that is wrong with it, each
/// as `field: why`.
pub fn read(id: &str, text: &str) -> Result<Connection, Vec<String>> {
    if !is_id(id) {
        return Err(vec![
            "id: the name of the file is 1 to 32 ASCII letters, digits, - or _".to_owned(),
        ]);
    }
    let document = DOCUMENT.parse(text)?;
    let fields = &document.fields;
    let mut problems = Vec::new();

    let format = match fields.text("format") {
        Some("ydraw") => Some(GatewayFormat::YachtDevicesRaw),
        Some("actisense") => Some(GatewayFormat::ActisenseAscii),
        Some("ikonvert") => Some(GatewayFormat::Ikonvert),
        Some("candump") => Some(GatewayFormat::Candump),
        Some("actisense-binary") => Some(GatewayFormat::ActisenseBinary),
        _ => None,
    };
    // The frames of a CAN interface are read as the lines of a `candump` log (SPEC-0117).
    let socket = fields.text("kind") == Some(SOCKETCAN);
    if socket && fields.given().contains(&"format") {
        problems.push("format: a CAN interface has only its frames".to_owned());
    }
    let format = if socket {
        Some(GatewayFormat::Candump)
    } else {
        format
    };
    let kind = kind(&document, &mut problems);
    // A recorded file is replayed line by line (SPEC-0096).
    let interface = fields.text("interface");
    if interface.is_some() && format != Some(GatewayFormat::Candump) {
        problems.push("interface: only for the candump format".to_owned());
    }
    // The interface of a socket is where it is opened, not a filter on what it reads.
    let interface = interface.filter(|_| !socket);
    let transducers = transducers(&document, format.is_some(), &mut problems);
    let send_to = fields.text("send_to").and_then(destination);
    let course_output = course_output(&document, kind.as_ref(), format, &mut problems);
    let course_bearings = fields.text("course_bearings");
    if course_bearings.is_some() && !fields.given().contains(&"course_output") {
        problems.push("course_bearings: only with course_output".to_owned());
    }
    let course_bearings = course_bearings.and_then(CourseBearings::named);
    let relay = relay(&document, kind.as_ref(), format, &mut problems);
    let alert_output = alert_output(&document, kind.as_ref(), format, &mut problems);
    // The limits of the fields keep the numbers in range.
    let priority = fields
        .integer("priority")
        .and_then(|n| u16::try_from(n).ok());
    let late = fields.integer("late").and_then(|n| u64::try_from(n).ok());

    match kind {
        Some(kind) if problems.is_empty() => Ok(Connection {
            id: id.to_owned(),
            label: fields.text("name").unwrap_or(id).to_owned(),
            priority: priority.unwrap_or(100),
            enabled: fields.yes("enabled").unwrap_or(true),
            kind,
            format,
            interface: interface.map(str::to_owned),
            late: Duration::from_secs(late.unwrap_or_default()),
            late_from_tags: fields.yes("late_from_tags").unwrap_or(false),
            transducers,
            course_output,
            course_bearings: course_bearings.unwrap_or_default(),
            send_to,
            relay,
            engine_bus: fields.yes("engine_bus").unwrap_or(false),
            alert_output,
        }),
        _ => Err(problems),
    }
}

/// The kind with its address, from the fields of that kind; fields of another kind are refused.
fn kind(document: &Document, problems: &mut Vec<String>) -> Option<Kind> {
    let fields = &document.fields;
    let kind = fields.text("kind")?;
    let own: &[&str] = match kind {
        "tcp" => &["host", "port"],
        "udp" => &["host", "port", "send_to"],
        "serial" => &["path", "speed"],
        "log" => &["file"],
        SOCKETCAN => &["engine_bus"],
        _ => &["port", "allow"],
    };
    for name in fields.given() {
        if OF_A_KIND.contains(name) && !own.contains(name) {
            problems.push(format!("{name}: not a field of this kind"));
        }
    }
    for name in own {
        // The speed of a serial port is detected when it is not said; a destination is for output.
        if !["speed", "send_to", "engine_bus"].contains(name) && !fields.given().contains(name) {
            problems.push(format!("{name}: missing"));
        }
    }
    let port = fields.integer("port").and_then(|n| u16::try_from(n).ok());
    let host_and_port = || {
        let (host, port) = (fields.text("host")?, port?);
        // An IPv6 address is written in brackets before a port.
        Some(if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]:{port}")
        } else {
            format!("{host}:{port}")
        })
    };
    match kind {
        "tcp" => host_and_port().map(Kind::Tcp),
        "udp" => host_and_port().map(Kind::Udp),
        "serial" => {
            let speed = fields.integer("speed").and_then(|n| u32::try_from(n).ok());
            // The rates of an iKonvert are not established, and a `candump` is a recording's
            // format (SPEC-0025, Decision 4).
            let fixed = matches!(fields.text("format"), Some("ikonvert" | "candump"));
            if fixed && speed.is_none() {
                problems.push("speed: needed with this format on a serial port".to_owned());
            }
            let speed = speed.map_or(Baud::Auto, Baud::Fixed);
            Some(Kind::Serial(fields.text("path")?.to_owned(), speed))
        }
        "log" => Some(Kind::Log(PathBuf::from(fields.text("file")?))),
        SOCKETCAN => {
            if !cfg!(target_os = "linux") {
                problems.push("kind: SocketCAN needs Linux".to_owned());
            }
            let Some(interface) = fields.text("interface") else {
                problems.push("interface: missing".to_owned());
                return None;
            };
            Some(Kind::SocketCan(interface.to_owned()))
        }
        _ => {
            let entries = fields.list("allow")?;
            let list = parse_allowlist(&entries.join(",")).ok();
            let Some(list) = list.filter(|list| !list.is_empty()) else {
                problems.push("allow: a server needs an address that may connect".to_owned());
                return None;
            };
            Some(Kind::Listen(port?, list))
        }
    }
}

/// Why nothing can be written to a connection of this kind and format; `None` when something can
/// (SPEC-0147, SPEC-0157).
fn unwritable(
    document: &Document,
    kind: Option<&Kind>,
    format: Option<GatewayFormat>,
) -> Option<&'static str> {
    let messages = takes_messages(format);
    if document.fields.yes("engine_bus") == Some(true) {
        return Some("nothing is written to an engine bus");
    }
    // What a UDP address or a server's clients are sent is sentences only (SPEC-0157).
    match kind {
        // Frames go on the bus of a CAN interface (SPEC-0251).
        Some(Kind::SocketCan(_)) => None,
        Some(Kind::Tcp(_) | Kind::Serial(..)) => (format.is_some() && !messages)
            .then_some("only for a connection that carries NMEA 0183, actisense-binary or ydraw"),
        Some(Kind::Udp(_)) if !document.fields.given().contains(&"send_to") => {
            Some("a udp connection needs send_to")
        }
        Some(Kind::Udp(_) | Kind::Listen(..)) => format
            .is_some()
            .then_some("only NMEA 0183 is sent on udp and listen connections"),
        _ => Some("only for a tcp, serial, udp, listen or socketcan connection"),
    }
}

/// Whether NMEA 2000 is written to a gateway of this format: whole messages (SPEC-0152), or frames
/// from the engine's own address (SPEC-0190).
fn takes_messages(format: Option<GatewayFormat>) -> bool {
    matches!(
        format,
        Some(GatewayFormat::ActisenseBinary | GatewayFormat::YachtDevicesRaw)
    )
}

/// The values to pass on to this connection (SPEC-0160), each once.
fn relay(
    document: &Document,
    kind: Option<&Kind>,
    format: Option<GatewayFormat>,
    problems: &mut Vec<String>,
) -> Vec<RelayKind> {
    let mut chosen = Vec::new();
    for kind in document
        .fields
        .list("relay")
        .unwrap_or_default()
        .iter()
        .filter_map(|name| RelayKind::named(name))
    {
        if !chosen.contains(&kind) {
            chosen.push(kind);
        }
    }
    let sentences = !takes_messages(format) && !matches!(kind, Some(Kind::SocketCan(_)));
    let engine = (sentences && chosen.contains(&RelayKind::Engine))
        .then_some("engine is for NMEA 2000: actisense-binary, ydraw or socketcan");
    let refused = unwritable(document, kind, format).or(engine);
    if let Some(why) = refused.filter(|_| !chosen.is_empty()) {
        problems.push(format!("relay: {why}"));
    }
    chosen
}

/// What alerts are written to this connection as (SPEC-0189), each once.
fn alert_output(
    document: &Document,
    kind: Option<&Kind>,
    format: Option<GatewayFormat>,
    problems: &mut Vec<String>,
) -> Vec<AlertFormat> {
    let mut chosen = Vec::new();
    for named in document
        .fields
        .list("alert_output")
        .unwrap_or_default()
        .iter()
        .filter_map(|name| AlertFormat::named(name))
    {
        if !chosen.contains(&named) {
            chosen.push(named);
        }
    }
    let protocol = if format == Some(GatewayFormat::ActisenseBinary) {
        Protocol::Nmea2000
    } else {
        Protocol::Nmea0183
    };
    let frames = (format == Some(GatewayFormat::YachtDevicesRaw))
        .then_some("alerts are not written to a ydraw gateway");
    let can = matches!(kind, Some(Kind::SocketCan(_)))
        .then_some("alerts are not written to a CAN interface");
    let refused = unwritable(document, kind, format)
        .or(frames)
        .or(can)
        .or_else(|| {
            (!chosen.iter().all(|named| named.protocol() == protocol)).then_some(
                "alr and alf are NMEA 0183; alert is for actisense-binary, which takes only it",
            )
        });
    if let Some(why) = refused.filter(|_| !chosen.is_empty()) {
        problems.push(format!("alert_output: {why}"));
    }
    chosen
}

/// The sentences of the course to write to this connection (SPEC-0147), each once.
fn course_output(
    document: &Document,
    kind: Option<&Kind>,
    format: Option<GatewayFormat>,
    problems: &mut Vec<String>,
) -> Vec<CourseSentence> {
    let mut chosen = Vec::new();
    for sentence in document
        .fields
        .list("course_output")
        .unwrap_or_default()
        .iter()
        .filter_map(|name| CourseSentence::named(name))
    {
        if !chosen.contains(&sentence) {
            chosen.push(sentence);
        }
    }
    let messages = takes_messages(format) || matches!(kind, Some(Kind::SocketCan(_)));
    let refused = unwritable(document, kind, format);
    let refused = refused.or_else(|| {
        (!chosen.iter().all(|sentence| sentence.carried_by(messages))).then_some(
            "navigation and route are for actisense-binary, ydraw and socketcan, which take only them and xte",
        )
    });
    if let Some(why) = refused.filter(|_| !chosen.is_empty()) {
        problems.push(format!("course_output: {why}"));
    }
    chosen
}

/// The assigned transducers (SPEC-0075).
fn transducers(document: &Document, gateway: bool, problems: &mut Vec<String>) -> Vec<Assignment> {
    let tables = document.table("transducer");
    if gateway && !tables.is_empty() {
        problems.push("transducer: a gateway has no transducers to name".to_owned());
        return Vec::new();
    }
    let mut taken: Vec<Assignment> = Vec::new();
    for (number, table) in (1..).zip(tables) {
        let (Some(kind), Some(name), Some(path)) = (
            table.text("type").and_then(|text| text.chars().next()),
            table.text("name"),
            table.text("path"),
        ) else {
            continue;
        };
        let mut refuse = |field: &str, why: &str| {
            problems.push(format!("transducer.{number}.{field}: {why}"));
        };
        let Some(assignment) = Assignment::new(kind, name, path) else {
            refuse("path", "not a path for this type of transducer");
            continue;
        };
        if taken.iter().any(|a| a.path() == path) {
            refuse("path", "the path is given twice");
        } else if taken.iter().any(|a| (a.kind(), a.name()) == (kind, name)) {
            refuse("name", "the transducer is given twice");
        } else {
            taken.push(assignment);
        }
    }
    taken
}

// --- All of them --------------------------------------------------------------------------------

/// The connections in the order of preference: those that are not late first, then by priority, then
/// by id.
pub fn preference(connections: &[Connection]) -> Vec<&Connection> {
    let mut order: Vec<&Connection> = connections.iter().collect();
    order.sort_by_key(|c| (tier(c.priority, c.late, c.late_from_tags), &c.id));
    order
}

/// How preferred a connection with this `priority` and lateness is, a lower one coming first: one
/// that is not late before one that is, then by the number (SPEC-0169).
pub(crate) fn tier(priority: u16, late: Duration, late_from_tags: bool) -> u32 {
    (u32::from(!late.is_zero() || late_from_tags) << 16) | u32::from(priority)
}

/// The files of one reading: for each id its text, or why it cannot be read.
pub type Reading = BTreeMap<String, Result<String, String>>;

/// What is in force after a reading.
#[derive(Debug, Default, PartialEq)]
pub struct Update {
    /// The connections, by id.
    pub connections: Vec<Connection>,
    /// What is wrong now and was not said after the reading before.
    pub problems: Vec<String>,
}

/// The files that count: each once two readings in a row show it the same, so that one half written is
/// not taken; the first reading counts at once.
#[derive(Debug, Default)]
pub(crate) struct Settled {
    last: Option<Reading>,
    settled: Reading,
}

impl Settled {
    pub(crate) fn update(&mut self, reading: Reading) {
        let last = self.last.as_ref();
        for (id, file) in &reading {
            if last.is_none_or(|last| last.get(id) == Some(file)) {
                self.settled.insert(id.clone(), file.clone());
            }
        }
        // Gone in this reading and the one before.
        self.settled.retain(|id, _| {
            reading.contains_key(id) || last.is_some_and(|last| last.contains_key(id))
        });
        self.last = Some(reading);
    }

    pub(crate) fn files(&self) -> &Reading {
        &self.settled
    }

    /// Takes what the engine itself wrote or removed, which need not be read twice.
    pub(crate) fn put(&mut self, id: &str, file: Option<Result<String, String>>) {
        for reading in [&mut self.settled].into_iter().chain(&mut self.last) {
            match &file {
                Some(file) => reading.insert(id.to_owned(), file.clone()),
                None => reading.remove(id),
            };
        }
    }
}

/// The documents as the readings of the directory show them. A file counts once two readings in a row
/// show it the same, so that one half written is not taken; the first reading counts at once.
#[derive(Debug, Default)]
pub struct Files {
    settled: Settled,
    /// The last good form of each connection.
    good: BTreeMap<String, Connection>,
    said: BTreeSet<String>,
}

impl Files {
    /// Takes the next reading.
    pub fn update(&mut self, reading: Reading) -> Update {
        self.settled.update(reading);
        self.judge()
    }

    /// Takes a document that the engine has written itself, which counts at once.
    pub fn written(&mut self, id: &str, text: String) -> Update {
        self.settled.put(id, Some(Ok(text)));
        self.judge()
    }

    /// The connections in force, by id.
    pub fn in_force(&self) -> impl Iterator<Item = &Connection> {
        self.good.values()
    }

    fn judge(&mut self) -> Update {
        let settled = self.settled.files();
        self.good.retain(|id, _| settled.contains_key(id));

        let mut problems = Vec::new();
        let mut problem = |id: &str, why: &str| {
            problems.push(format!("{DIRECTORY}/{id}.toml: {why}"));
        };
        for (number, (id, file)) in settled.iter().enumerate() {
            if number >= MAX_DOCUMENTS {
                problem(id, "not applied: there are more than 64 connections");
                self.good.remove(id);
                continue;
            }
            match file.as_ref().map(|text| read(id, text)) {
                Ok(Ok(connection)) => {
                    self.good.insert(id.clone(), connection);
                }
                Ok(Err(found)) => found.iter().for_each(|why| problem(id, why)),
                Err(why) => problem(id, why),
            }
        }
        let mut taken = BTreeSet::new();
        let mut connections = Vec::new();
        for connection in self.good.values() {
            let mut names = connection.names();
            if !names.contains(&connection.id) {
                names.push(connection.id.clone());
            }
            match names.iter().find(|name| taken.contains(*name)) {
                Some(name) => problem(&connection.id, &format!("the name {name} is taken")),
                None => {
                    taken.extend(names);
                    connections.push(connection.clone());
                }
            }
        }
        let new = problems
            .iter()
            .filter(|p| !self.said.contains(*p))
            .cloned()
            .collect();
        self.said = problems.into_iter().collect();
        Update {
            connections,
            problems: new,
        }
    }
}

/// Reads the documents of a data directory: each `*.toml` of its folder that is not hidden. A data
/// directory with no folder has none; one that cannot be listed is an error, so that nothing is taken
/// for removed.
pub fn read_directory(data: &Path) -> io::Result<Reading> {
    read_folder(data, DIRECTORY)
}

/// [`read_directory`] for the documents of another folder.
pub fn read_folder(data: &Path, folder: &str) -> io::Result<Reading> {
    let entries = match std::fs::read_dir(data.join(folder)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound && data.is_dir() => {
            return Ok(Reading::new());
        }
        Err(error) => return Err(error),
    };
    let mut files = BTreeMap::new();
    for entry in entries {
        let path = entry?.path();
        let id = path
            .file_name()
            .map(|name| name.to_string_lossy())
            .filter(|name| !name.starts_with('.'))
            .and_then(|name| name.strip_suffix(".toml").map(str::to_owned));
        if let Some(id) = id {
            files.insert(id, path);
        }
    }
    Ok(files
        .into_iter()
        .enumerate()
        .map(|(number, (id, path))| {
            // Those beyond the limit are reported without being read.
            let text = if number < MAX_DOCUMENTS {
                read_file(&path)
            } else {
                Ok(String::new())
            };
            (id, text)
        })
        .collect())
}

/// The text of a file of a reasonable size.
pub(crate) fn read_file(path: &Path) -> Result<String, String> {
    let say = |error: io::Error| error.to_string();
    // Looked at first: opening a pipe would wait for its writer.
    if !std::fs::metadata(path).map_err(say)?.is_file() {
        return Err("not a file".to_owned());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(say)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(say)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("larger than 64 KiB".to_owned());
    }
    String::from_utf8(bytes).map_err(|_| "not text".to_owned())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[allow(clippy::expect_used)]
mod outputs_tests {
    //! SPEC-0188, criteria 5 to 7.

    use super::*;

    const TEXT: &str = "# mine\nschema = 1\nkind = \"tcp\" # the plotter\nhost = \"h\"\nport = 1\n\
        relay = [\"depth\"] # for the old sounder\n\n[[transducer]]\ntype = \"C\"\nname = \"x\"\n\
        path = \"environment.inside.refrigerator.temperature\"\n";

    fn choice(course: &[&str], relay: &[&str]) -> OutputChoice {
        OutputChoice {
            course: course.iter().map(|&n| n.to_owned()).collect(),
            bearings: Bearings::Magnetic,
            relay: relay.iter().map(|&n| n.to_owned()).collect(),
        }
    }

    #[test]
    fn only_the_output_keys_change() {
        let new = with_outputs("a", TEXT, &choice(&["apb"], &["wind"])).expect("changed");
        assert_eq!(
            new,
            TEXT.replace(
                "[\"depth\"] # for the old sounder\n",
                "[\"wind\"] # for the old sounder\ncourse_output = [\"apb\"]\n"
            )
        );
        let off = with_outputs("a", &new, &choice(&[], &[])).expect("changed");
        assert!(
            !off.contains("relay") && !off.contains("course_output"),
            "{off}"
        );
        assert!(
            off.contains("# mine")
                && off.contains("# the plotter")
                && off.contains("[[transducer]]")
        );
    }

    #[test]
    fn comments_of_a_key_that_is_taken_out_or_written_over_stay() {
        let text = "schema = 1\nkind = \"tcp\"\nhost = \"h\"\nport = 1\n# above\nrelay = [\n  \
            # inside\n  \"depth\", # beside\n] # behind\n";
        let kept = |text: &str| {
            for comment in ["# above", "# inside", "# beside", "# behind"] {
                assert!(text.contains(comment), "{comment}: {text}");
            }
        };
        kept(&with_outputs("a", text, &choice(&[], &["wind"])).expect("changed"));
        kept(&with_outputs("a", text, &choice(&[], &[])).expect("changed"));
    }

    #[test]
    fn a_file_is_replaced_whole_or_not_at_all() {
        let folder = std::env::temp_dir().join(format!("replace-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let file = folder.join("a.toml");
        std::fs::write(&file, "old").expect("old");
        // What stands in the way of the part file stops the change.
        std::fs::create_dir_all(folder.join(".a.toml.part")).expect("in the way");
        assert!(replace(&file, "new").is_err());
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "old");
        std::fs::remove_dir(folder.join(".a.toml.part")).expect("removed");
        replace(&file, "new").expect("replaced");
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "new");
        assert_eq!(std::fs::read_dir(&folder).expect("list").count(), 1);
        std::fs::remove_dir_all(&folder).expect("removed");
    }
}
