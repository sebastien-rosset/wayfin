//! A DSC call and the DSE expansion that follows it.
//!
//! Spec: `specs/0078-dsc-pairing-and-names.md`. Pure: time is an argument, nothing is read or written,
//! nothing panics. Use one [`DscAssembler`] per input. Nothing here reaches an alarm or the autopilot.

use std::time::Duration;

use super::{Dsc, Dse};
use crate::nmea0183::assemble::Limits;

/// What happened to a call.
#[derive(Debug, Clone, PartialEq)]
pub enum CallEvent {
    /// A call arrived. It is reported at once, whether or not more is to come.
    Received {
        /// The call.
        call: Dsc,
        /// Whether the call says an expansion follows.
        expansion_expected: bool,
    },
    /// The whole expansion of a call arrived.
    Expanded {
        /// The call.
        call: Dsc,
        /// The DSE sentences of the set, in order.
        expansions: Vec<Dse>,
    },
    /// The expansion of a call did not come.
    ExpansionMissing {
        /// The call.
        call: Dsc,
    },
    /// A DSE that belongs to no waiting call.
    Unmatched(Dse),
}

/// Pairs each DSC that expects an expansion with its DSE.
#[derive(Debug, Default)]
pub struct DscAssembler {
    _limits: Limits,
}

impl DscAssembler {
    /// Offers a call.
    pub fn push_call(&mut self, _now: Duration, _call: Dsc) -> Vec<CallEvent> {
        Vec::new()
    }

    /// Offers one sentence of an expansion.
    pub fn push_expansion(&mut self, _now: Duration, _expansion: Dse) -> Vec<CallEvent> {
        Vec::new()
    }

    /// Reports the calls whose expansion has not come in time.
    pub fn expire(&mut self, _now: Duration) -> Vec<CallEvent> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
