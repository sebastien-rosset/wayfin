//! The live state at one instant: what holds it, and how it is read.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use crate::{
    ActiveCourse, Alert, AnchorWatch, EngineDate, ExtentPart, Group, Key, Monotonic, MotionReading,
    Reading, ReceivedCourse, Receiver, SafetyMessage, SourceReading, Target,
};

/// An immutable view of everything known at one publish. The engine's store implements it in its own
/// layout; a client over a network implements it on what it received.
///
/// The methods that depend on the time take it as `now`. A client does not call them: it reads through
/// a [`View`], which carries the time.
pub trait Snapshot: Debug + Send + Sync {
    /// Larger for every snapshot that is published.
    fn sequence(&self) -> u64;

    /// When it was published.
    fn published_at(&self) -> Monotonic;

    /// Every key that a source has reported, in order. A key can be listed and have no selected value.
    fn keys(&self) -> Vec<Key>;

    /// The selected source's last value of a key, fresh or stale by its age at `now`; `None` when no
    /// source is selected.
    fn get(&self, key: &Key, now: Monotonic) -> Option<Reading>;

    /// Every source's last word on a key, in the order they first reported.
    fn sources(&self, key: &Key, now: Monotonic) -> Vec<SourceReading>;

    /// Every AIS target, in order of MMSI. The one with the own MMSI is marked, not left out.
    fn targets(&self) -> Box<dyn Iterator<Item = &Target> + '_>;

    /// The AIS target with this MMSI.
    fn target(&self, mmsi: u32) -> Option<&Target>;

    /// The AIS safety messages, the one heard longest ago first.
    fn safety_messages(&self) -> Box<dyn Iterator<Item = &SafetyMessage> + '_>;

    /// The course of every sender that says one at `now`, the preferred sender first.
    fn received_courses(&self, now: Monotonic) -> Vec<ReceivedCourse>;

    /// The course that another device says it is steering at `now`, from the preferred sender that
    /// has one. It is for showing only, and never the engine's own course.
    fn received_course(&self, now: Monotonic) -> Option<ReceivedCourse>;
}

/// A [`Snapshot`] read at one time on the engine's clock: ages and freshness are as of then.
#[derive(Debug, Clone)]
pub struct View {
    data: Arc<dyn Snapshot>,
    now: Monotonic,
    alerts: Arc<Vec<Alert>>,
    alerts_refused: u64,
    approaches: Arc<BTreeMap<u32, crate::Approach>>,
    devices: Arc<Vec<crate::BusDevice>>,
    received_routes: Arc<Vec<crate::ReceivedRoute>>,
    anchor: Option<AnchorWatch>,
    course: Option<ActiveCourse>,
    date: EngineDate,
    receivers: Arc<Vec<Receiver>>,
    radar_targets: Arc<Vec<crate::RadarTarget>>,
    replayed: bool,
}

impl View {
    /// What a handle gives: `data` as read at `now`, on the clock that stamped it.
    pub fn new(data: Arc<dyn Snapshot>, now: Monotonic) -> Self {
        Self {
            data,
            now,
            alerts: Arc::default(),
            alerts_refused: 0,
            approaches: Arc::default(),
            devices: Arc::default(),
            received_routes: Arc::default(),
            anchor: None,
            course: None,
            date: EngineDate::default(),
            receivers: Arc::default(),
            radar_targets: Arc::default(),
            replayed: false,
        }
    }

    /// The same view with these alerts, which the engine publishes beside the snapshot.
    #[must_use]
    pub fn with_alerts(mut self, alerts: Arc<Vec<Alert>>) -> Self {
        self.alerts = alerts;
        self
    }

    /// How many times a new alert found no room in the list (SPEC-0099).
    pub fn alerts_refused(&self) -> u64 {
        self.alerts_refused
    }

    /// The same view with this count of refused alerts.
    #[must_use]
    pub fn with_alerts_refused(mut self, refused: u64) -> Self {
        self.alerts_refused = refused;
        self
    }

    /// How close the target with this MMSI will come, if it can be assessed (SPEC-0108).
    pub fn approach(&self, mmsi: u32) -> Option<crate::Approach> {
        self.approaches.get(&mmsi).copied()
    }

    /// The bus devices that have said what they are, by the names of their sources.
    #[must_use]
    pub fn devices(&self) -> &[crate::BusDevice] {
        &self.devices
    }

    /// The device that `source` belongs to, when it has said what it is.
    #[must_use]
    pub fn device_of(&self, source: &crate::SourceId) -> Option<&crate::BusDevice> {
        self.devices.iter().find(|device| device.owns(source))
    }

    /// The same view with these bus devices, which the engine publishes beside the snapshot.
    #[must_use]
    pub fn with_devices(mut self, devices: Arc<Vec<crate::BusDevice>>) -> Self {
        self.devices = devices;
        self
    }

    /// The routes that other devices have sent (SPEC-0069).
    #[must_use]
    pub fn received_routes(&self) -> &[crate::ReceivedRoute] {
        &self.received_routes
    }

    /// The same view with these received routes, which the engine publishes beside the snapshot.
    #[must_use]
    pub fn with_received_routes(mut self, routes: Arc<Vec<crate::ReceivedRoute>>) -> Self {
        self.received_routes = routes;
        self
    }

    /// The same view with these approaches, by MMSI.
    #[must_use]
    pub fn with_approaches(mut self, approaches: Arc<BTreeMap<u32, crate::Approach>>) -> Self {
        self.approaches = approaches;
        self
    }

    /// The same view with this anchor watch.
    #[must_use]
    pub fn with_anchor(mut self, anchor: Option<AnchorWatch>) -> Self {
        self.anchor = anchor;
        self
    }

    /// The same view with this active course.
    #[must_use]
    pub fn with_course(mut self, course: Option<ActiveCourse>) -> Self {
        self.course = course;
        self
    }

    /// The same view with this date.
    #[must_use]
    pub fn with_date(self, date: EngineDate) -> Self {
        let mut view = self;
        view.date = date;
        view
    }

    /// Whether a log is being read, or the engine is a replay: what the view says of the boat and of
    /// the stations around it may not be how they are now (SPEC-0165, criterion 8).
    #[must_use]
    pub fn is_replayed(&self) -> bool {
        self.replayed
    }

    /// The same view, saying whether it is of a played log.
    #[must_use]
    pub fn with_replayed(mut self, replayed: bool) -> Self {
        self.replayed = replayed;
        self
    }

    /// The same view with these radar targets.
    #[must_use]
    pub fn with_radar_targets(mut self, targets: Arc<Vec<crate::RadarTarget>>) -> Self {
        self.radar_targets = targets;
        self
    }

    /// The targets the radars track (SPEC-0182). They are not AIS targets, and no alarm comes of them.
    #[must_use]
    pub fn radar_targets(&self) -> &[crate::RadarTarget] {
        &self.radar_targets
    }

    /// The same view with these receivers, which the engine publishes beside the snapshot.
    #[must_use]
    pub fn with_receivers(mut self, receivers: Arc<Vec<Receiver>>) -> Self {
        self.receivers = receivers;
        self
    }

    /// What each GNSS receiver says of itself (SPEC-0181).
    pub fn receivers(&self) -> &[Receiver] {
        &self.receivers
    }

    /// When this view was taken, on the engine's monotonic clock.
    pub fn now(&self) -> Monotonic {
        self.now
    }

    /// The engine's date at the time of this view, and where it is from (SPEC-0153).
    pub fn date(&self) -> EngineDate {
        self.date
    }

    /// The course the engine is navigating, if any (SPEC-0143).
    pub fn course(&self) -> Option<&ActiveCourse> {
        self.course.as_ref()
    }

    /// The anchor watch, if there is one (SPEC-0106).
    pub fn anchor(&self) -> Option<&AnchorWatch> {
        self.anchor.as_ref()
    }

    /// The alerts, in the order they were raised (SPEC-0099).
    pub fn alerts(&self) -> &[Alert] {
        &self.alerts
    }

    /// The snapshot itself. Two views with no publish between them share it.
    pub fn data(&self) -> &Arc<dyn Snapshot> {
        &self.data
    }

    /// How long before this view `instant` was.
    pub fn age(&self, instant: Monotonic) -> Duration {
        self.now.since(instant)
    }

    /// Every key that a source has reported, in order.
    pub fn keys(&self) -> Vec<Key> {
        self.data.keys()
    }

    /// The selected value of a key: see [`Snapshot::get`].
    pub fn get(&self, key: &Key) -> Option<Reading> {
        self.data.get(key, self.now)
    }

    /// Every source's last word on a key.
    pub fn sources(&self, key: &Key) -> Vec<SourceReading> {
        self.data.sources(key, self.now)
    }

    /// Every AIS target, in order of MMSI.
    pub fn targets(&self) -> impl Iterator<Item = &Target> {
        self.data.targets()
    }

    /// The AIS target with this MMSI.
    pub fn target(&self, mmsi: u32) -> Option<&Target> {
        self.data.target(mmsi)
    }

    /// Where a target is and how it moves.
    pub fn motion<'a>(&self, target: &'a Target) -> Option<MotionReading<'a>> {
        target.motion(self.now)
    }

    /// The parts of a target's size and area that were heard lately.
    pub fn extents<'a>(&self, target: &'a Target) -> impl Iterator<Item = &'a Group<ExtentPart>> {
        target.extents(self.now)
    }

    /// The AIS safety messages, the one heard longest ago first.
    pub fn safety_messages(&self) -> impl Iterator<Item = &SafetyMessage> {
        self.data.safety_messages()
    }

    /// The course that another device says it is steering.
    pub fn received_course(&self) -> Option<ReceivedCourse> {
        self.data.received_course(self.now)
    }

    /// The course of every sender that says one, the preferred sender first.
    pub fn received_courses(&self) -> Vec<ReceivedCourse> {
        self.data.received_courses(self.now)
    }
}
