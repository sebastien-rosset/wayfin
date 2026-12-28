//! What the engine writes to the boat (SPEC-0188): what a client reads of it, and how it switches it.

/// What can be written to a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carries {
    /// Nothing: a log, a CAN interface, a gateway whose frames the engine does not write.
    Nothing,
    /// NMEA 0183 sentences.
    Sentences,
    /// NMEA 2000 messages, through a gateway that takes them whole.
    Messages,
}

/// The reference of the bearings that can say only one (SPEC-0170).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Bearings {
    /// As a magnetic compass reads them.
    #[default]
    Magnetic,
    /// From true north.
    True,
}

/// Why nothing is being written for something that is switched on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFault {
    /// An input is too old.
    Stale,
    /// The value cannot be written.
    Unwritable,
    /// Nothing was written for too long.
    Silent,
    /// The connection did not take it.
    WriteFailed,
}

/// The state of one thing that is switched on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputState {
    /// It has been written, and nothing is wrong.
    Sending,
    /// There is nothing to send and no caution: no course, a course not yet confirmed, a replayed
    /// log, or no report to pass on yet.
    Waiting,
    /// The caution `output.stopped` or `relay.stopped` applies.
    Stopped(OutputFault),
    /// The connection is disabled or cannot be opened.
    NotOpen,
    /// The course goes to a preferred connection.
    NotChosen,
}

/// One thing that is switched on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switched {
    /// Its name, as in a connection document.
    pub name: String,
    /// What it is doing.
    pub state: OutputState,
}

/// What one connection document says the engine writes to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// The id of the connection document.
    pub connection: String,
    /// What can be written to it.
    pub carries: Carries,
    /// The parts of the active course that are on (`course_output`).
    pub course: Vec<Switched>,
    /// The reference of their bearings (`course_bearings`).
    pub bearings: Bearings,
    /// The measured values that are passed on to it (`relay`).
    pub relay: Vec<Switched>,
}

/// What is to be on for one connection: the three fields of its document together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutputChoice {
    /// The names of `course_output`; none switches the course off.
    pub course: Vec<String>,
    /// `course_bearings`.
    pub bearings: Bearings,
    /// The names of `relay`; none switches relaying off.
    pub relay: Vec<String>,
}

/// Why nothing was switched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputRefused {
    /// There is no connection document of this id.
    NoConnection,
    /// The connection cannot carry what was asked; the text says why.
    CannotCarry(String),
    /// The document on disk cannot be read; the text says why.
    Unreadable(String),
    /// The document could not be written; the text says why.
    NotWritten(String),
    /// The engine has stopped.
    EngineStopped,
}

/// The operations of the *safety* group (ADR-0003) on what the engine writes to the boat. A client
/// that holds only [`crate::Engine`] has none:
///
// SPEC-0188, criterion 11.
/// ```compile_fail,E0599
/// use engine_api::{Engine, OutputChoice, OutputControl};
///
/// fn switch(engine: &dyn Engine) {
///     let _ = engine.set_outputs("nmea", &OutputChoice::default());
/// }
/// ```
pub trait OutputControl {
    /// Makes this what is written to the connection, in its document and at once.
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    fn set_outputs(&self, connection: &str, choice: &OutputChoice) -> Result<(), OutputRefused>;
}
