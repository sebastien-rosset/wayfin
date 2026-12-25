//! Man overboard and distress beacons (SPEC-0114): what a client is told when it asks.

/// Why `raise_mob` did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotRaised {
    /// The button's alarm is already live.
    Already,
    /// There is no room for another alert.
    NoRoom,
    /// The engine no longer runs.
    EngineStopped,
}

/// Why `end_alert` did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotEnded {
    /// There is no such alert.
    NoSuchAlert,
    /// Its producer knows when it is over; it is not ended by hand.
    NotByHand,
    /// It has ended.
    Already,
    /// The engine no longer runs.
    EngineStopped,
}
