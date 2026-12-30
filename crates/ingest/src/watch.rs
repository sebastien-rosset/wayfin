//! The records that a crew's watch writes to the boat, and what the boat confirms of them
//! (SPEC-0232). Pure logic: the radio is `transport`'s, the file is `engine`'s.

/// The service that the boat offers.
pub const SERVICE: u128 = 0x0bbcbb14_90f9_4097_b989_4d7742c36cbf;
/// What a watch writes a record to.
pub const RECORD: u128 = 0x2fd5e58f_c6f7_4a67_add1_79d215a51150;
/// What the boat notifies a confirmation on.
pub const CONFIRMATION: u128 = 0xd63fc13a_dabc_46e4_aa10_b972562ec43a;

/// The bytes of one record.
pub const LENGTH: usize = 20;

/// The means of one window of a watch's sensors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    /// The watch's own number.
    pub watch: u8,
    /// Counts the watch's records, and wraps.
    pub sequence: u16,
    /// UTC seconds since 1970.
    pub second: u32,
    /// Tenths of a second after `second`.
    pub tenth: u8,
    /// The watch keeps no record older than this one.
    pub oldest: bool,
    /// Mean acceleration on three axes, in thousandths of standard gravity, as the watch sends it.
    pub acceleration: [i16; 3],
    /// Mean turning rate on three axes, in tenths of a degree a second, as the watch sends it.
    pub turning: [i16; 3],
}

/// The bytes are not a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotARecord;

impl Record {
    /// Reads what a watch wrote.
    ///
    /// # Errors
    ///
    /// When the bytes are not a record.
    pub fn parse(_bytes: &[u8]) -> Result<Self, NotARecord> {
        Err(NotARecord)
    }
}

/// What has been received from each watch.
#[derive(Debug, Default)]
pub struct Received {}

impl Received {
    /// Takes a record, and says whether it is one that was not received before.
    pub fn take(&mut self, _record: &Record) -> bool {
        false
    }

    /// What to notify for a watch: its number, and the sequence number of the newest record
    /// received with none missing before it. Nothing until the watch has said which record is the
    /// oldest it keeps.
    #[must_use]
    pub fn confirmation(&self, _watch: u8) -> Option<[u8; 3]> {
        None
    }
}

#[cfg(test)]
mod tests;
