//! Whole messages built from the sentences of a group: GSV satellites, RTE routes and TXT texts.
//!
//! Spec: `specs/0016-nmea0183-gsv-and-routes.md` and `specs/0018-nmea0183-text-alarms-vendor.md`. Pure: time is an argument, nothing is read or
//! written, nothing panics. Each assembler wraps the `assemble::Assembler` of SPEC-0014; use one per
//! input (SPEC-0014, Decision 1).

use std::time::Duration;

use super::MAX_SENTENCE_LEN;
use super::ais::{Bits, unarmor};
use super::assemble::{Assembler, Counters, GroupKey, Limits, Outcome, Reject};
use super::parse::{
    AisChannel, Gsv, RouteMode, Rte, SatelliteInView, Talker, Txt, Vdm, WaypointId,
};
use super::tag::Split;

/// What a push to a typed assembler did.
#[derive(Debug, Clone, PartialEq)]
pub enum Assembled<T> {
    /// The message is complete.
    Complete(T),
    /// The sentence was kept; more are expected.
    Pending,
    /// The sentence was not accepted (SPEC-0014 criteria 19 and 20).
    Rejected(Reject),
    /// The sentences of the group disagree with each other; the group is gone.
    Inconsistent,
}

/// All the satellites of one GSV group.
#[derive(Debug, Clone, PartialEq)]
pub struct SatellitesInView {
    /// Talker.
    pub talker: Talker,
    /// Satellites in view, as the sender counts them.
    pub satellites_in_view: Option<u8>,
    /// The signal id, as sent.
    pub signal_id: Option<String>,
    /// Every satellite of the group, in the order sent.
    pub satellites: Vec<SatelliteInView>,
}

impl SatellitesInView {
    /// The signal the id names on this talker's system (SPEC-0032).
    pub fn signal(&self) -> Option<super::signal::Signal> {
        super::signal::signal(self.talker, self.signal_id.as_deref()?)
    }
}

/// All the waypoints of one RTE route.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// Talker.
    pub talker: Talker,
    /// Complete or working route.
    pub mode: Option<RouteMode>,
    /// The route's identifier.
    pub route_id: Option<WaypointId>,
    /// Every waypoint of the route, in the order sent.
    pub waypoints: Vec<WaypointId>,
}

/// A whole TXT message.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// Talker.
    pub talker: Talker,
    /// The text identifier, as sent.
    pub text_id: Option<u8>,
    /// The text of every sentence, joined in order with nothing between (SPEC-0018, Decision 3).
    pub text: Option<String>,
}

/// The payload of a whole AIS message (SPEC-0019): read it with [`super::ais::decode`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AisFrame {
    /// Talker of the sentences.
    pub talker: Talker,
    /// True for VDO (this ship's own transponder), false for VDM.
    pub own: bool,
    /// The channel the sentences named, if any.
    pub channel: Option<AisChannel>,
    /// The payload bits, without the padding.
    pub bits: Bits,
}

/// Assembles VDM and VDO sentences into whole AIS payloads.
#[derive(Debug)]
pub struct AisAssembler {
    inner: Assembler<Vdm>,
}

impl AisAssembler {
    /// An assembler with the given bounds.
    pub fn new(limits: Limits) -> Self {
        Self {
            inner: Assembler::new(limits),
        }
    }

    /// Offers one sentence of a message.
    pub fn push(&mut self, now: Duration, sentence: Vdm) -> Assembled<AisFrame> {
        // VDM and VDO are different groups: a message from another ship is never completed by one
        // from this ship (SPEC-0019 criterion 11).
        let key = GroupKey {
            talker: sentence.talker.as_str().to_string(),
            sentence_type: if sentence.own { "VDO" } else { "VDM" }.to_string(),
            sequence: sentence.sequence,
        };
        let (total, number) = (sentence.total_sentences, sentence.number);
        match self.inner.push(now, key, total, number, sentence) {
            Outcome::Pending => Assembled::Pending,
            Outcome::Rejected(reason) => Assembled::Rejected(reason),
            Outcome::Complete(parts) => combine_ais(parts),
        }
    }

    /// Drops the groups that have waited longer than the timeout; the number dropped.
    pub fn expire(&mut self, now: Duration) -> usize {
        self.inner.expire(now)
    }

    /// Groups waiting for more sentences.
    pub fn pending(&self) -> usize {
        self.inner.pending()
    }

    /// What the assembler has done so far.
    pub fn counters(&self) -> Counters {
        self.inner.counters()
    }
}

/// Most sentences one TXT message may have: the most its total field can name (SPEC-0018).
pub const MAX_TEXT_SENTENCES: u8 = 99;

/// Assembles TXT sentences into a whole message.
#[derive(Debug)]
pub struct TextAssembler {
    inner: Assembler<Txt>,
}

impl TextAssembler {
    /// An assembler with the given bounds.
    pub fn new(limits: Limits) -> Self {
        Self {
            inner: Assembler::new(limits).with_max_fragments(MAX_TEXT_SENTENCES),
        }
    }

    /// Offers one sentence of a message.
    pub fn push(&mut self, now: Duration, sentence: Txt) -> Assembled<Text> {
        let key = key(&sentence.talker, "TXT");
        let (total, number) = (sentence.total_sentences, sentence.number);
        match self.inner.push(now, key, total, number, sentence) {
            Outcome::Pending => Assembled::Pending,
            Outcome::Rejected(reason) => Assembled::Rejected(reason),
            Outcome::Complete(parts) => combine_text(parts),
        }
    }

    /// Discards the messages that have waited too long at `now`; returns how many.
    pub fn expire(&mut self, now: Duration) -> usize {
        self.inner.expire(now)
    }

    /// The number of messages waiting for their next sentence.
    pub fn pending(&self) -> usize {
        self.inner.pending()
    }

    /// The cumulative counters of the underlying assembler.
    pub fn counters(&self) -> Counters {
        self.inner.counters()
    }
}

/// Most lines one tag block group may have.
pub const MAX_GROUP_LINES: u8 = 99;

/// Collects the sentences of a tag block `g` group, whatever their types are (SPEC-0014). A group is
/// named by its identifier and the source of its first line, so that two stations may use one
/// identifier at once. Senders usually name the source on the first line only: a later line without
/// one joins the waiting group of its identifier, if there is exactly one.
#[derive(Debug)]
pub struct TagGroupAssembler {
    inner: Assembler<String>,
}

impl TagGroupAssembler {
    /// An assembler with the given bounds.
    pub fn new(limits: Limits) -> Self {
        Self {
            inner: Assembler::new(limits).with_max_fragments(MAX_GROUP_LINES),
        }
    }

    /// Offers one line. A line with no group, or with a sentence longer than
    /// [`MAX_SENTENCE_LEN`], is rejected as an invalid fragment.
    pub fn push(&mut self, now: Duration, line: &Split<'_>) -> Assembled<Vec<String>> {
        let tag = line.tag.as_ref().and_then(|tag| tag.as_ref().ok());
        let found = tag
            .filter(|_| line.sentence.len() <= MAX_SENTENCE_LEN)
            .and_then(|tag| Some((tag, tag.group?)));
        let Some((tag, group)) = found else {
            return outcome(self.inner.refuse(now, Reject::InvalidFragment));
        };
        // A group too old to be joined must not count.
        self.inner.expire(now);
        let id = group.id.to_string();
        let source = match &tag.source {
            Some(source) => source.clone(),
            None if group.number > 1 => {
                let mut waiting = self.inner.talkers(&id);
                match (waiting.next(), waiting.next()) {
                    (Some(only), None) => only.to_owned(),
                    // None, or two stations' groups and no way to tell which is meant.
                    _ => String::new(),
                }
            }
            None => String::new(),
        };
        let key = GroupKey {
            talker: source,
            sentence_type: id,
            sequence: None,
        };
        // A number too large for a byte is above the limit too.
        let total = u8::try_from(group.total).unwrap_or(u8::MAX);
        let number = u8::try_from(group.number).unwrap_or(u8::MAX);
        let sentence = line.sentence.to_owned();
        outcome(self.inner.push(now, key, total, number, sentence))
    }

    /// Discards the groups that have waited too long at `now`; returns how many.
    pub fn expire(&mut self, now: Duration) -> usize {
        self.inner.expire(now)
    }

    /// The number of groups waiting for their next line.
    pub fn pending(&self) -> usize {
        self.inner.pending()
    }

    /// The cumulative counters of the underlying assembler.
    pub fn counters(&self) -> Counters {
        self.inner.counters()
    }
}

fn outcome(outcome: Outcome<String>) -> Assembled<Vec<String>> {
    match outcome {
        Outcome::Pending => Assembled::Pending,
        Outcome::Rejected(reason) => Assembled::Rejected(reason),
        Outcome::Complete(sentences) => Assembled::Complete(sentences),
    }
}

/// Assembles GSV sentences into the satellites of a whole group.
#[derive(Debug)]
pub struct GsvAssembler {
    inner: Assembler<Gsv>,
}

impl GsvAssembler {
    /// An assembler with the given bounds.
    pub fn new(limits: Limits) -> Self {
        Self {
            inner: Assembler::new(limits),
        }
    }

    /// Offers one sentence of a group.
    pub fn push(&mut self, now: Duration, sentence: Gsv) -> Assembled<SatellitesInView> {
        let key = key(&sentence.talker, "GSV");
        let (total, number) = (sentence.total_sentences, sentence.number);
        match self.inner.push(now, key, total, number, sentence) {
            Outcome::Pending => Assembled::Pending,
            Outcome::Rejected(reason) => Assembled::Rejected(reason),
            Outcome::Complete(parts) => combine_satellites(parts),
        }
    }

    /// Discards the groups that have waited too long at `now`; returns how many.
    pub fn expire(&mut self, now: Duration) -> usize {
        self.inner.expire(now)
    }

    /// The number of groups waiting for their next sentence.
    pub fn pending(&self) -> usize {
        self.inner.pending()
    }

    /// The cumulative counters of the underlying assembler.
    pub fn counters(&self) -> Counters {
        self.inner.counters()
    }
}

/// Assembles RTE sentences into a whole route.
#[derive(Debug)]
pub struct RouteAssembler {
    inner: Assembler<Rte>,
}

impl RouteAssembler {
    /// An assembler with the given bounds.
    pub fn new(limits: Limits) -> Self {
        Self {
            inner: Assembler::new(limits),
        }
    }

    /// Offers one sentence of a route.
    pub fn push(&mut self, now: Duration, sentence: Rte) -> Assembled<Route> {
        let key = key(&sentence.talker, "RTE");
        let (total, number) = (sentence.total_sentences, sentence.number);
        match self.inner.push(now, key, total, number, sentence) {
            Outcome::Pending => Assembled::Pending,
            Outcome::Rejected(reason) => Assembled::Rejected(reason),
            Outcome::Complete(parts) => combine_route(parts),
        }
    }

    /// Discards the routes that have waited too long at `now`; returns how many.
    pub fn expire(&mut self, now: Duration) -> usize {
        self.inner.expire(now)
    }

    /// The number of routes waiting for their next sentence.
    pub fn pending(&self) -> usize {
        self.inner.pending()
    }

    /// The cumulative counters of the underlying assembler.
    pub fn counters(&self) -> Counters {
        self.inner.counters()
    }
}

/// The key of a group: talker and sentence type, no sequence id (SPEC-0016).
fn key(talker: &Talker, sentence_type: &str) -> GroupKey {
    GroupKey {
        talker: talker.as_str().to_string(),
        sentence_type: sentence_type.to_string(),
        sequence: None,
    }
}

/// The satellites of a completed group, or `Inconsistent` when its sentences disagree on the count
/// in view or on the signal id (SPEC-0016, Decision 7).
fn combine_satellites(parts: Vec<Gsv>) -> Assembled<SatellitesInView> {
    let Some((first, others)) = parts.split_first() else {
        return Assembled::Inconsistent;
    };
    let agree = others.iter().all(|part| {
        part.satellites_in_view == first.satellites_in_view && part.signal_id == first.signal_id
    });
    if !agree {
        return Assembled::Inconsistent;
    }
    Assembled::Complete(SatellitesInView {
        talker: first.talker,
        satellites_in_view: first.satellites_in_view,
        signal_id: first.signal_id.clone(),
        satellites: parts.iter().flat_map(|p| p.satellites.clone()).collect(),
    })
}

/// The route of a completed group, or `Inconsistent` when its sentences disagree on the mode or the
/// route id.
fn combine_route(parts: Vec<Rte>) -> Assembled<Route> {
    let Some((first, others)) = parts.split_first() else {
        return Assembled::Inconsistent;
    };
    let agree = others
        .iter()
        .all(|part| part.mode == first.mode && part.route_id == first.route_id);
    if !agree {
        return Assembled::Inconsistent;
    }
    Assembled::Complete(Route {
        talker: first.talker,
        mode: first.mode,
        route_id: first.route_id.clone(),
        waypoints: parts.iter().flat_map(|p| p.waypoints.clone()).collect(),
    })
}

/// The payload of a completed AIS message, or `Inconsistent` when a sentence before the last has
/// padding bits or the sentences name different channels (SPEC-0019 criterion 10).
fn combine_ais(parts: Vec<Vdm>) -> Assembled<AisFrame> {
    let (Some(first), Some(last)) = (parts.first(), parts.last()) else {
        return Assembled::Inconsistent;
    };
    let padded_early = parts
        .iter()
        .take(parts.len() - 1)
        .any(|part| part.fill_bits != 0);
    if padded_early || parts.iter().any(|part| part.channel != first.channel) {
        return Assembled::Inconsistent;
    }
    let payload: String = parts.iter().map(|part| part.payload.as_str()).collect();
    match unarmor(&payload, last.fill_bits) {
        Ok(bits) => Assembled::Complete(AisFrame {
            talker: first.talker,
            own: first.own,
            channel: first.channel,
            bits,
        }),
        Err(_) => Assembled::Inconsistent,
    }
}

/// The text of a completed message, or `Inconsistent` when its sentences disagree on the text
/// identifier. The text is the parts joined with nothing between them (SPEC-0018, Decision 3), and
/// absent when every part is.
fn combine_text(parts: Vec<Txt>) -> Assembled<Text> {
    let Some((first, others)) = parts.split_first() else {
        return Assembled::Inconsistent;
    };
    if !others.iter().all(|part| part.text_id == first.text_id) {
        return Assembled::Inconsistent;
    }
    let mut text: Option<String> = None;
    for part in &parts {
        if let Some(piece) = &part.text {
            text.get_or_insert_with(String::new).push_str(piece);
        }
    }
    Assembled::Complete(Text {
        talker: first.talker,
        text_id: first.text_id,
        text,
    })
}

#[cfg(test)]
mod tests;
