//! A running engine: its own thread, and the handle that a client reads it through (SPEC-0086).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use engine_api::{
    ActiveCourse, AlertId, AnchorRefused, AnchorSector, AnchorSuggestion, AnchorWatch, AppFix,
    Arrivals, ArrivalsRefused, Connection, CoursePoint, CourseRefused, DisplayZone, DownReason,
    Engine, Event, FixRefused, History, Id, JobChange, JobError, JobRead, KEPT_NOTICES,
    KEPT_TRANSITIONS, Known, LimitControl, LimitRefused, LimitSetting, LinkState, LocalTime,
    LocalTimes, LoggedPoint, Magnetic, MagneticError, MagneticModel, MagneticUpdate, ModelKind,
    ModelUpdateError, ModelUpdated, Monotonic, NotAcknowledged, NotEnded, NotRaised, NotSilenced,
    Notice, Output, OutputChoice, OutputControl, OutputRefused, Placed, Positions, ReplayControl,
    ReplayPace, ReplayRefused, Route, Safety, Sample, SignalKServer, TimeRefused, TrackPoint,
    Tracked, Transition, UpdateError, Updated, View, When, WhenError, Zone, ZoneFileStatus,
    ZoneUpdate,
};
use engine_api::{Area, ZoneChange, ZoneCrossing, ZoneMap, ZoneMapError, ZoneMaps};
use geodesy::magnetic::{Date, LegCourse, Variation};
use geodesy::{Distance, Leg, Position};
use navcore::alerts::{AlertsCell, RefusedCell, Times};
use navcore::anchor::{Watch, ahead, radius_in_range, sector_in_range, suggested_radius};
use navcore::collision::{ApproachCell, Limits};
use navcore::date::DateKeeper;
use navcore::devices::DevicesCell;
use navcore::radar::RadarCell;
use navcore::received_routes::ReceivedRoutesCell;
use navcore::receivers::ReceiversCell;
use navcore::store::SnapshotCell;

use crate::local_time::{self, Display};
use transport::{ConnectionId, Reason, RunClock, State};

use crate::actions::{self, Service, SoundPlayer};
use crate::active_course::{CourseOp, Keeper};
use crate::alert_log::{AlertLog, Status};
use crate::anchor::{self, Saved};
use crate::config;
use crate::copies::{self, Copies};
use crate::inputs::Inputs;
use crate::inputs::computer_clock;
use crate::inputs::documents::{self, Files, Update, read_directory, read_folder};
use crate::limits;
use crate::magnetic;
use crate::recording::{self, Recorder};
use crate::replay::Scratch;
use crate::track_log::Pace;
use crate::values::{self, Offset, Spans, ValuesLog};
use crate::watches::{self, Watches};
use database::alerts::{Entry, Saved as SavedAlerts};

/// How often the documents are read.
const READ_EVERY: Duration = Duration::from_secs(1);

/// Starts an engine on a data directory: its saved settings, connections, recordings and actions,
/// which it follows as the files change. What cannot be read or opened is a notice, not a failure.
///
/// # Errors
///
/// The directory is not one, or the engine's thread could not be started.
pub fn start(data: &Path) -> Result<Handle, String> {
    start_on(data, None, None)
}

/// [`start`], with the `sound` action played by the application's own player (SPEC-0345). It is
/// given here so that an alert restored from before is heard.
///
/// # Errors
///
/// As [`start`].
pub fn start_with_player(data: &Path, player: SoundPlayer) -> Result<Handle, String> {
    start_on(data, None, Some(player))
}

/// [`start`], with time counted on a replay's clock when there is one.
pub(crate) fn start_on(
    data: &Path,
    clock: Option<Arc<RunClock>>,
    player: Option<SoundPlayer>,
) -> Result<Handle, String> {
    let registry = config::registry().map_err(|_| "the settings of the app are badly defined")?;
    let saved = config::load(&registry, data)?;
    let mut said = Said::default();
    for problem in saved.problems.iter() {
        said.push(Event::Problem(problem.clone()));
    }
    let (signal_k, problem) = crate::signal_k::asked(&saved);
    if let Some(problem) = problem {
        said.push(Event::Problem(problem));
    }
    let mut inputs = Inputs::start(&[]);
    if let Some(clock) = &clock {
        inputs.run_on(Arc::clone(clock));
    }
    // Before anything is read from the engine's clock, and before any producer speaks.
    let (alert_log, saved_alerts) =
        AlertLog::start(data).map_err(|error| format!("the engine could not start: {error}"))?;
    if let Some(saved) = saved_alerts {
        inputs.restore_alerts(saved);
    }
    inputs.set_own_mmsi(
        saved
            .text(navcore::settings::OWN_MMSI)
            .and_then(navcore::settings::mmsi),
    );
    let (magnetic, problem) = magnetic::Store::load(data);
    if let Some(problem) = problem {
        said.push(Event::Problem(problem));
    }
    let model_first = magnetic::model_first(saved.text(navcore::settings::VARIATION_SOURCE));
    let in_force = magnetic.in_use();
    inputs.set_variation(in_force.models(), model_first);
    let from_bow = match saved.get(navcore::settings::GNSS_FROM_BOW) {
        Some((::config::Value::Number(metres), _)) => Some(*metres),
        _ => None,
    };
    if let Some((::config::Value::Number(metres), _)) = saved.get(navcore::settings::ARRIVAL_RADIUS)
    {
        inputs.set_arrival_radius(*metres);
    }
    let interval = match saved.get(navcore::settings::TRACK_INTERVAL) {
        Some((::config::Value::Integer(seconds), _)) => u64::try_from(*seconds).unwrap_or(1),
        _ => navcore::settings::DEFAULT_TRACK_INTERVAL.unsigned_abs(),
    };
    let interval = Duration::from_secs(interval);
    let limit = match saved.get(navcore::settings::VALUES_LIMIT) {
        Some((::config::Value::Integer(bytes), _)) => u64::try_from(*bytes).ok(),
        _ => None,
    }
    .unwrap_or(navcore::settings::DEFAULT_VALUES_LIMIT.unsigned_abs());
    let values = ValuesLog::start(data, limit)
        .map_err(|error| format!("the engine could not start: {error}"))?;
    let (zones, problem) = local_time::Zones::load(data);
    if let Some(problem) = problem {
        said.push(Event::Problem(problem));
    }
    let (keeper, problem) = Keeper::open(data, &mut inputs);
    if let Some(problem) = problem {
        said.push(Event::Problem(problem));
    }
    match Recorder::start(data) {
        Ok(recorder) => inputs.record_with(recorder),
        Err(error) => said.push(Event::NotRecording(error.to_string())),
    }
    let mut actions = Service::new(data);
    if let Some(player) = player {
        actions.play_with(player);
    }
    inputs.act_with(actions);
    inputs.identify(data);
    let mut documents = Documents::new(data.to_owned(), registry);
    // What is wrong with the settings has been said.
    documents.alarm_problems = saved.problems.iter().cloned().collect();
    documents.display_problems = documents.alarm_problems.clone();
    documents.look(&mut inputs, &mut said);

    let cell = inputs.pipeline().cell();
    let alerts = inputs.pipeline().alerts();
    let alerts_refused = inputs.pipeline().alerts_refused();
    let approaches = inputs.pipeline().approaches();
    let receivers = inputs.pipeline().receivers();
    let devices = inputs.pipeline().devices();
    let received_routes = inputs.pipeline().received_routes();
    let radar = inputs.pipeline().radar();
    let reading_log = inputs.reading_log();
    let (asks, asked) = mpsc::channel();
    let origin = inputs.origin();
    let base = inputs.base();
    let shared = Arc::new(Mutex::new(Shared {
        said,
        connections: Vec::new(),
        outputs: Vec::new(),
        limits: Vec::new(),
        finished: false,
        transitions: VecDeque::new(),
        anchor: None,
        course: None,
        dates: inputs.pipeline().dates().clone(),
        display: documents.display.clone(),
        position: None,
        arrival: None,
    }));
    // Before the engine's thread: a start that fails leaves nothing running.
    let problems = Arc::clone(&shared);
    let copies = Copies::start(data.to_owned(), copies::EVERY, move |problem| {
        lock(&problems).said.push(Event::Problem(problem));
    })
    .map_err(|error| format!("the engine could not start: {error}"))?;
    let asked_of_watches = crate::watches::asked(&saved);
    let (watches, feed) = if asked_of_watches.receive || asked_of_watches.send {
        let heard = Arc::clone(&shared);
        match Watches::start(data, asked_of_watches, move |event| {
            lock(&heard).said.push(event);
        }) {
            Ok((watches, feed)) => (Some(watches), feed),
            Err(why) => {
                lock(&shared)
                    .said
                    .push(Event::Problem(format!("watch link: {why}")));
                (None, None)
            }
        }
    } else {
        (None, None)
    };
    let stop = Arc::new(AtomicBool::new(false));
    let mut running = Running {
        inputs,
        documents,
        states: BTreeMap::new(),
        long_said: BTreeSet::new(),
        shared: Arc::clone(&shared),
        asked,
        from_bow,
        keeper,
        pace: Pace::new(interval),
        values,
        alert_log,
        alert_status: None,
        // Due at once, so that the clock of a run in which nothing changes is saved too.
        alerts_kept: Instant::now().checked_sub(CLOCK_EVERY),
        offset: Offset::default(),
        run: Spans::default(),
        unmoved: Vec::new(),
        dated: Dated::No,
        magnetic: magnetic.clone(),
        zones: zones.clone(),
        in_force,
        feed: feed.map(|to| (to, Instant::now())),
        clock: clock.clone(),
    };
    running.publish(Said::default());
    let stopped = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("engine".to_owned())
        .spawn(move || running.run(&stopped))
        .map_err(|error| format!("the engine could not start: {error}"))?;
    // A replay downloads nothing. The runner is not waited for when the engine stops: it stops at
    // the next request, and a job it leaves running is taken up again.
    let bundled = Arc::new(Mutex::new(None));
    if clock.is_none() {
        let given = Arc::clone(&bundled);
        let (data, stopped) = (data.to_owned(), Arc::clone(&stop));
        let boat = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("downloads".to_owned())
            .spawn(move || {
                let here = || {
                    let known = lock(&boat).position;
                    known.filter(|(_, fresh)| *fresh).map(|(at, _)| at)
                };
                let bundled = || given.lock().unwrap_or_else(PoisonError::into_inner).clone();
                crate::jobs::run_while(&data, &stopped, &here, &bundled);
            })
            .map_err(|error| format!("the engine could not start: {error}"))?;
    }
    Ok(Handle {
        data: data.to_owned(),
        bundled,
        replayed: None,
        clock,
        signal_k,
        watches,
        copies: Some(copies),
        cell,
        alerts,
        alerts_refused,
        approaches,
        receivers,
        devices,
        received_routes,
        radar,
        reading_log,
        asks,
        origin,
        base,
        shared,
        zones,
        magnetic,
        stop,
        thread: Some(thread),
    })
}

/// How often the engine's clock is saved while there are alerts and nothing changes.
const CLOCK_EVERY: Duration = Duration::from_secs(60);

/// The slowest and the fastest a replay runs: faster than this the engine falls behind its own
/// clock, and values would look older than they are.
const SPEEDS: std::ops::RangeInclusive<f64> = 0.1..=50.0;

impl ReplayControl for Handle {
    fn pace(&self) -> Option<ReplayPace> {
        self.clock.as_ref().map(|clock| ReplayPace {
            speed: clock.speed(),
            paused: clock.paused(),
        })
    }

    fn set_paused(&self, paused: bool) -> Result<(), ReplayRefused> {
        let clock = self.clock.as_ref().ok_or(ReplayRefused::NotAReplay)?;
        // Looked at under the lock that the engine's thread ends under.
        let shared = lock(&self.shared);
        if !paused && shared.finished {
            return Err(ReplayRefused::Ended);
        }
        clock.set_paused(paused);
        Ok(())
    }

    fn set_speed(&self, speed: f64) -> Result<(), ReplayRefused> {
        let clock = self.clock.as_ref().ok_or(ReplayRefused::NotAReplay)?;
        if !SPEEDS.contains(&speed) {
            return Err(ReplayRefused::Speed);
        }
        clock.set_speed(speed);
        Ok(())
    }
}

/// A running engine. Dropping it stops the engine and every connection.
#[derive(Debug)]
pub struct Handle {
    /// The data directory the engine runs on.
    data: PathBuf,
    /// The world map that came with the program, as the client gave it (SPEC-0292).
    bundled: Arc<Mutex<Option<PathBuf>>>,
    /// The working directory of a replay instance, removed when the handle is dropped; `None` for
    /// an engine on a boat's own directory.
    replayed: Option<Scratch>,
    /// The clock of a replay.
    clock: Option<Arc<RunClock>>,
    /// What the settings ask of a Signal K server.
    signal_k: Option<SignalKServer>,
    cell: SnapshotCell,
    alerts: AlertsCell,
    alerts_refused: RefusedCell,
    approaches: ApproachCell,
    receivers: ReceiversCell,
    devices: DevicesCell,
    received_routes: ReceivedRoutesCell,
    radar: RadarCell,
    /// Whether a log is being read.
    reading_log: Arc<AtomicBool>,
    asks: Sender<Ask>,
    origin: transport::Time,
    /// What the engine's clock showed at `origin`.
    base: Duration,
    shared: Arc<Mutex<Shared>>,
    zones: local_time::Zones,
    pub(crate) magnetic: magnetic::Store,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    watches: Option<Watches>,
    copies: Option<Copies>,
}

impl Handle {
    /// The download jobs of the engine's data directory, as [`crate::jobs`] gives, with passages
    /// planned from where the boat is now (SPEC-0280).
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    pub fn jobs(&self) -> Result<impl JobRead + JobChange + std::fmt::Debug + use<>, JobError> {
        let known = lock(&self.shared).position;
        let here = known.filter(|(_, fresh)| *fresh).map(|(at, _)| at);
        let bundled = self
            .bundled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        crate::jobs::Queue::open_at(&self.data, here).map(|queue| queue.with_bundled(bundled))
    }

    /// Says where the world map that came with the program is, as it is given to
    /// [`crate::world_map`], so that the download job counts it as held (SPEC-0292).
    pub fn bundled_world_map(&self, path: &Path) {
        *self.bundled.lock().unwrap_or_else(PoisonError::into_inner) = Some(path.to_owned());
    }

    /// Takes a position from the application's platform (SPEC-0345), as a source after every
    /// connection.
    ///
    /// # Errors
    ///
    /// When it is not one a boat can be at now, or the engine replays a log or has stopped.
    pub fn give_position(&self, fix: &AppFix) -> Result<(), FixRefused> {
        if self.replayed.is_some() {
            return Err(FixRefused::Replay);
        }
        crate::inputs::app::checked(fix)?;
        self.safety("the application")
            .ask(|to| Ask::Position(*fix, to))
            .unwrap_or(Err(FixRefused::EngineStopped))
    }

    /// The operations of the *safety* group for a client that is named `client` (SPEC-0104). Whoever
    /// holds the handle decides who is given them.
    #[must_use]
    pub fn safety(&self, client: &str) -> ClientSafety {
        ClientSafety {
            client: client.to_owned(),
            asks: self.asks.clone(),
        }
    }
}

impl Handle {
    /// The switching of outputs for a client that is named `client` (SPEC-0188). It is of the
    /// *safety* group, as [`Handle::safety`].
    #[must_use]
    pub fn output_control(&self, client: &str) -> ClientSafety {
        self.safety(client)
    }
}

impl Handle {
    /// The changing of limits for a client that is named `client` (SPEC-0110). It is of the
    /// *safety* group, as [`Handle::safety`].
    #[must_use]
    pub fn limit_control(&self, client: &str) -> ClientSafety {
        self.safety(client)
    }
}

impl LimitControl for ClientSafety {
    fn set_limit(&self, limit: &LimitSetting) -> Result<(), LimitRefused> {
        self.ask(|to| Ask::SetLimit(limit.clone(), self.client.clone(), to))
            .unwrap_or(Err(LimitRefused::EngineStopped))
    }

    fn remove_limit(&self, name: &str) -> Result<(), LimitRefused> {
        self.ask(|to| Ask::RemoveLimit(name.to_owned(), self.client.clone(), to))
            .unwrap_or(Err(LimitRefused::EngineStopped))
    }
}

impl OutputControl for ClientSafety {
    fn set_outputs(&self, connection: &str, choice: &OutputChoice) -> Result<(), OutputRefused> {
        self.ask(|to| {
            Ask::SetOutputs(
                connection.to_owned(),
                choice.clone(),
                self.client.clone(),
                to,
            )
        })
        .unwrap_or(Err(OutputRefused::EngineStopped))
    }
}

/// The [`Safety`] of one client of a running engine.
#[derive(Debug, Clone)]
pub struct ClientSafety {
    client: String,
    asks: Sender<Ask>,
}

impl ClientSafety {
    /// Asks the engine's thread and waits for what it did.
    fn ask<T>(&self, ask: impl FnOnce(SyncSender<T>) -> Ask) -> Option<T> {
        let (reply, answer) = mpsc::sync_channel(1);
        // An engine that stopped drops what it was asked, and with it the way to answer.
        self.asks.send(ask(reply)).ok()?;
        answer.recv().ok()
    }

    fn course(&self, op: CourseOp) -> Result<(), CourseRefused> {
        self.ask(|to| Ask::Course(op, to))
            .unwrap_or(Err(CourseRefused::EngineStopped))
    }
}

impl Safety for ClientSafety {
    fn raise_mob(&self) -> Result<(), NotRaised> {
        self.ask(|to| Ask::RaiseMob(self.client.clone(), to))
            .unwrap_or(Err(NotRaised::EngineStopped))
    }

    fn end_alert(&self, id: AlertId) -> Result<(), NotEnded> {
        self.ask(|to| Ask::EndAlert(id, self.client.clone(), to))
            .unwrap_or(Err(NotEnded::EngineStopped))
    }

    fn set_anchor(&self, anchor: Option<Position>, radius: f64) -> Result<Placed, AnchorRefused> {
        self.ask(|to| Ask::SetAnchor(anchor, radius, self.client.clone(), to))
            .unwrap_or(Err(AnchorRefused::EngineStopped))
    }

    fn set_anchor_radius(&self, radius: f64) -> Result<(), AnchorRefused> {
        self.ask(|to| Ask::SetAnchorRadius(radius, to))
            .unwrap_or(Err(AnchorRefused::EngineStopped))
    }

    fn set_anchor_sector(&self, sector: Option<AnchorSector>) -> Result<(), AnchorRefused> {
        self.ask(|to| Ask::SetAnchorSector(sector, to))
            .unwrap_or(Err(AnchorRefused::EngineStopped))
    }

    fn suggest_anchor_radius(
        &self,
        rode: f64,
        depth: Option<f64>,
    ) -> Result<AnchorSuggestion, AnchorRefused> {
        self.ask(|to| Ask::SuggestAnchorRadius(rode, depth, to))
            .unwrap_or(Err(AnchorRefused::EngineStopped))
    }

    fn stop_anchor(&self) -> Result<(), AnchorRefused> {
        self.ask(Ask::StopAnchor)
            .unwrap_or(Err(AnchorRefused::EngineStopped))
    }

    fn go_to(&self, to: CoursePoint) -> Result<(), CourseRefused> {
        self.course(CourseOp::GoTo(to))
    }

    fn follow(&self, route: &Id, reversed: bool, first: usize) -> Result<(), CourseRefused> {
        self.course(CourseOp::Follow(route.clone(), reversed, first))
    }

    fn next_point(&self) -> Result<(), CourseRefused> {
        self.course(CourseOp::Step(true))
    }

    fn previous_point(&self) -> Result<(), CourseRefused> {
        self.course(CourseOp::Step(false))
    }

    fn apply_route_changes(&self) -> Result<(), CourseRefused> {
        self.course(CourseOp::Apply)
    }

    fn stop_course(&self) -> Result<(), CourseRefused> {
        self.course(CourseOp::Stop)
    }

    fn acknowledge(&self, id: AlertId) -> Result<(), NotAcknowledged> {
        let (reply, answer) = mpsc::sync_channel(1);
        let ask = Ask::Acknowledge(id, self.client.clone(), reply);
        // An engine that stopped drops what it was asked, and with it the way to answer.
        self.asks
            .send(ask)
            .map_err(|_| NotAcknowledged::EngineStopped)?;
        answer.recv().map_err(|_| NotAcknowledged::EngineStopped)?
    }

    fn silence(&self, id: AlertId) -> Result<(), NotSilenced> {
        let (reply, answer) = mpsc::sync_channel(1);
        let ask = Ask::Silence(id, self.client.clone(), reply);
        self.asks
            .send(ask)
            .map_err(|_| NotSilenced::EngineStopped)?;
        answer.recv().map_err(|_| NotSilenced::EngineStopped)?
    }
}

/// What a client asks of the engine's thread, with where the answer goes.
#[derive(Debug)]
enum Ask {
    SetOutputs(
        String,
        OutputChoice,
        String,
        SyncSender<Result<(), OutputRefused>>,
    ),
    SetLimit(LimitSetting, String, SyncSender<Result<(), LimitRefused>>),
    RemoveLimit(String, String, SyncSender<Result<(), LimitRefused>>),
    /// A position of the application.
    Position(AppFix, SyncSender<Result<(), FixRefused>>),
    /// The magnetic models changed.
    Models(SyncSender<()>),
    Acknowledge(AlertId, String, SyncSender<Result<(), NotAcknowledged>>),
    Silence(AlertId, String, SyncSender<Result<(), NotSilenced>>),
    SetAnchor(
        Option<Position>,
        f64,
        String,
        SyncSender<Result<Placed, AnchorRefused>>,
    ),
    SetAnchorRadius(f64, SyncSender<Result<(), AnchorRefused>>),
    DisplayZone(String, SyncSender<Result<(), String>>),
    SetAnchorSector(Option<AnchorSector>, SyncSender<Result<(), AnchorRefused>>),
    SuggestAnchorRadius(
        f64,
        Option<f64>,
        SyncSender<Result<AnchorSuggestion, AnchorRefused>>,
    ),
    StopAnchor(SyncSender<Result<(), AnchorRefused>>),
    Course(CourseOp, SyncSender<Result<(), CourseRefused>>),
    RaiseMob(String, SyncSender<Result<(), NotRaised>>),
    EndAlert(AlertId, String, SyncSender<Result<(), NotEnded>>),
    Track(Tracked, Monotonic, Monotonic, SyncSender<Vec<TrackPoint>>),
    Values(
        engine_api::Path,
        Monotonic,
        Monotonic,
        SyncSender<Vec<Sample>>,
    ),
    Known(Tracked, Monotonic, SyncSender<Known>),
    Route(
        Id,
        SyncSender<Result<engine_api::Saved<Route>, ArrivalsRefused>>,
    ),
    CourseArrivals(Option<f64>, SyncSender<Result<Arrivals, ArrivalsRefused>>),
    CoursePositions(
        Vec<i64>,
        Option<f64>,
        SyncSender<Result<Positions, ArrivalsRefused>>,
    ),
}

/// An answer that is ready, to be given once what it did can be read.
type Answer = Box<dyn FnOnce() + Send>;

/// Gives `result` to whoever asked, later. A client that went away needs no answer.
fn answer<T: Send + 'static>(to: SyncSender<T>, result: T) -> Answer {
    Box::new(move || {
        let _ = to.send(result);
    })
}

mod arrivals;

impl Handle {
    /// One request's clocks.
    fn asking<'a>(
        &'a self,
        file: &'a timezones::ZoneFile,
    ) -> local_time::Asking<
        impl Fn() -> Option<i64> + 'a,
        impl Fn(Option<i64>) -> local_time::Facts + 'a,
    > {
        local_time::Asking::new(
            || self.now(),
            |millis| local_time::Facts {
                millis,
                ..self.facts(file)
            },
        )
    }

    /// What decides the display zone and when now is.
    fn facts(&self, file: &timezones::ZoneFile) -> local_time::Facts {
        // Read first: an engine that stopped has no fresh position.
        let failed = self.has_failed();
        let now = crate::inputs::monotonic(self.base + self.origin.elapsed());
        let computer = computer_clock();
        // Before the lock, which the engine's thread waits for.
        let computer_zone = local_time::this_computer(file);
        let shared = lock(&self.shared);
        local_time::Facts {
            choice: shared.display.choice,
            offset_minutes: shared.display.offset_minutes,
            zone_name: shared.display.zone_name.clone(),
            computer: computer_zone,
            position: shared
                .position
                .map(|(position, fresh)| (position, fresh && !failed)),
            arrival: shared.arrival,
            millis: shared.dates.date(now, Some(computer)).millis,
        }
    }
}

impl LocalTimes for Handle {
    fn display_zone(&self) -> DisplayZone {
        let file = self.zones.file();
        local_time::display(&file, &file, &self.facts(&file))
    }

    fn instant(&self, when: &When) -> Result<i64, WhenError> {
        let file = self.zones.file();
        self.asking(&file).instant(&file, when)
    }

    fn time_in(&self, zone: &Zone, when: &When) -> Result<LocalTime, WhenError> {
        let file = self.zones.file();
        let asking = self.asking(&file);
        asking.time_in(&file, zone, asking.instant(&file, when)?)
    }

    fn now(&self) -> Option<i64> {
        Engine::read(self).date().millis
    }

    fn zone_file(&self) -> ZoneFileStatus {
        self.zones.status()
    }
}

impl ZoneMaps for Handle {
    fn zone_map(&self, area: &Area, when: &When) -> Result<ZoneMap, ZoneMapError> {
        let at = self
            .instant(when)
            .map_err(|why| local_time::refused("when", why))?;
        crate::zone_map::map(&self.zones.file(), area, at)
    }

    fn zone_map_within(
        &self,
        corners: &[Position; 4],
        when: &When,
    ) -> Result<ZoneMap, ZoneMapError> {
        let at = self
            .instant(when)
            .map_err(|why| local_time::refused("when", why))?;
        crate::zone_map::map_within(&self.zones.file(), corners, at)
    }

    fn next_zone_change(
        &self,
        position: Position,
        when: &When,
    ) -> Result<Option<ZoneChange>, ZoneMapError> {
        let at = self
            .instant(when)
            .map_err(|why| local_time::refused("when", why))?;
        Ok(crate::zone_map::next_change(
            &self.zones.file(),
            position,
            at,
        ))
    }

    fn zone_crossings(
        &self,
        route: &[Position],
        departure: &When,
        speed: f64,
    ) -> Result<Vec<ZoneCrossing>, ZoneMapError> {
        let at = self
            .instant(departure)
            .map_err(|why| local_time::refused("departure", why))?;
        crate::zone_map::crossings(&self.zones.file(), route, at, speed)
    }
}

impl ZoneUpdate for Handle {
    fn set_display_zone(&self, zone: &str) -> Result<(), String> {
        // On the engine's thread, which holds the settings in force.
        let (reply, answer) = mpsc::sync_channel(1);
        let asked = self.asks.send(Ask::DisplayZone(zone.to_owned(), reply));
        // An engine that stopped drops what it was asked, and with it the way to answer.
        asked
            .ok()
            .and_then(|()| answer.recv().ok())
            .unwrap_or_else(|| Err("the engine has stopped".to_owned()))
    }

    fn update_zone_file(&self) -> Result<Updated, UpdateError> {
        // On the caller's thread: the input goes on while the file is fetched.
        self.zones.update_by_hand()
    }
}

impl Handle {
    /// The date of a time of a request.
    fn magnetic_date(&self, when: &When) -> Result<Date, MagneticError> {
        self.instant(when).map(magnetic::date_of).map_err(|why| {
            MagneticError::Time(TimeRefused {
                what: "time".to_owned(),
                why,
            })
        })
    }
}

impl Magnetic for Handle {
    fn model(&self, when: &When) -> Result<Option<MagneticModel>, MagneticError> {
        Ok(self.magnetic.in_use().model(self.magnetic_date(when)?))
    }

    fn problem(&self) -> Option<String> {
        self.magnetic.in_use().problem()
    }

    fn variation(&self, position: Position, when: &When) -> Result<Variation, MagneticError> {
        let date = self.magnetic_date(when)?;
        self.magnetic.in_use().variation(position, date)
    }

    fn course_at(
        &self,
        leg: &Leg,
        distance: Distance,
        when: &When,
    ) -> Result<LegCourse, MagneticError> {
        let date = self.magnetic_date(when)?;
        self.magnetic.in_use().course_at(leg, distance, date)
    }
}

impl MagneticUpdate for Handle {
    fn update_magnetic_model(&self, kind: ModelKind) -> Result<ModelUpdated, ModelUpdateError> {
        // Fetched on the caller's thread: the input goes on meanwhile.
        let millis = Engine::read(self)
            .date()
            .millis
            .unwrap_or_else(crate::inputs::computer_clock);
        self.magnetic
            .update_by_hand(kind, magnetic::date_of(millis), |_| {
                // Nothing to do when the engine has stopped: the file is saved.
                let _ = self.question(Ask::Models);
            })
    }
}

impl Handle {
    /// Asks the engine's thread and waits; `None` when it has stopped.
    fn question<T>(&self, ask: impl FnOnce(SyncSender<T>) -> Ask) -> Option<T> {
        let (reply, answer) = mpsc::sync_channel(1);
        self.asks.send(ask(reply)).ok()?;
        answer.recv().ok()
    }
}

impl History for Handle {
    fn track(&self, of: Tracked, from: Monotonic, to: Monotonic) -> Vec<TrackPoint> {
        self.question(|reply| Ask::Track(of, from, to, reply))
            .unwrap_or_default()
    }

    fn values(&self, path: &engine_api::Path, from: Monotonic, to: Monotonic) -> Vec<Sample> {
        self.question(|reply| Ask::Values(path.clone(), from, to, reply))
            .unwrap_or_default()
    }

    fn known(&self, of: Tracked, at: Monotonic) -> Known {
        self.question(|reply| Ask::Known(of, at, reply))
            .unwrap_or(Known::Nothing)
    }
}

impl Engine for Handle {
    fn is_replay(&self) -> bool {
        self.replayed.is_some()
    }

    fn read(&self) -> View {
        // Loaded before the clock is read, so that no value is from after the time of the read.
        let data = self.cell.load();
        // Read after the data: a log says it is read before any of it is stored.
        let replayed = marked_replayed(
            self.clock.is_some(),
            self.reading_log.load(Ordering::SeqCst),
        );
        let alerts = self.alerts.load();
        let mut anchor = lock(&self.shared).anchor.clone();
        // A distance that nothing renews is not shown as the distance now.
        if self.has_failed()
            && let Some(anchor) = &mut anchor
        {
            anchor.distance = None;
        }
        let mut course = lock(&self.shared).course.clone();
        // Nor is what was computed for the leg.
        if self.has_failed()
            && let Some(course) = &mut course
        {
            course.values = None;
        }
        let now = crate::inputs::monotonic(self.base + self.origin.elapsed());
        let computer = computer_clock();
        let date = lock(&self.shared).dates.date(now, Some(computer));
        // What an engine that stopped last saw is not in view.
        let (receivers, radar) = if self.has_failed() {
            (Arc::default(), Arc::default())
        } else {
            (self.receivers.load(), self.radar.load())
        };
        let approaches = if self.has_failed() {
            Arc::default()
        } else {
            self.approaches.load()
        };
        let devices = if self.has_failed() {
            Arc::default()
        } else {
            self.devices.load()
        };
        let routes = if self.has_failed() {
            Arc::default()
        } else {
            self.received_routes.load()
        };
        View::new(data, now)
            .with_received_routes(routes)
            .with_devices(devices)
            .with_approaches(approaches)
            .with_date(date)
            .with_alerts(alerts)
            .with_alerts_refused(*self.alerts_refused.load())
            .with_receivers(receivers)
            .with_radar_targets(radar)
            .with_anchor(anchor)
            .with_course(course)
            .with_replayed(replayed)
    }

    fn outputs(&self) -> Vec<Output> {
        if self.has_failed() {
            return Vec::new();
        }
        lock(&self.shared).outputs.clone()
    }

    fn limits(&self) -> Vec<LimitSetting> {
        if self.has_failed() {
            return Vec::new();
        }
        lock(&self.shared).limits.clone()
    }

    fn connections(&self) -> Vec<Connection> {
        // What an engine that stopped last saw is not how things are.
        if self.has_failed() {
            return Vec::new();
        }
        lock(&self.shared).connections.clone()
    }

    fn notices(&self, after: u64) -> Vec<Notice> {
        lock(&self.shared)
            .said
            .kept
            .iter()
            .filter(|notice| notice.number > after)
            .cloned()
            .collect()
    }

    fn alert_transitions(&self, after: u64) -> Vec<Transition> {
        lock(&self.shared)
            .transitions
            .iter()
            .filter(|transition| transition.sequence > after)
            .cloned()
            .collect()
    }

    fn is_finished(&self) -> bool {
        lock(&self.shared).finished
    }

    fn has_failed(&self) -> bool {
        // The thread ends only when the handle is dropped, so one that has ended has panicked.
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn signal_k(&self) -> Option<SignalKServer> {
        self.signal_k.clone()
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // A panic of the engine's thread has been printed where it happened.
            let _ = thread.join();
        }
        // After the connections are closed: a copy that is being made is waited for.
        self.copies.take();
        self.watches.take();
    }
}

/// What the engine's thread shares with the handle besides the snapshot.
#[derive(Debug)]
struct Shared {
    said: Said,
    connections: Vec<Connection>,
    outputs: Vec<Output>,
    limits: Vec<LimitSetting>,
    finished: bool,
    /// The last [`KEPT_TRANSITIONS`] of the alerts.
    transitions: VecDeque<Transition>,
    anchor: Option<AnchorWatch>,
    course: Option<ActiveCourse>,
    /// What chooses the date; the date itself is worked out when it is read.
    dates: DateKeeper,
    /// The display zone of the settings.
    display: Display,
    /// The last own position since the start, and whether it is fresh.
    position: Option<(Position, bool)>,
    /// The last point of the active course.
    arrival: Option<Position>,
}

impl Shared {
    fn keep(&mut self, new: impl IntoIterator<Item = Transition>) {
        for transition in new {
            if self.transitions.len() >= KEPT_TRANSITIONS {
                self.transitions.pop_front();
            }
            self.transitions.push_back(transition);
        }
    }
}

/// The notices that are kept.
#[derive(Debug, Default)]
struct Said {
    kept: VecDeque<Notice>,
    /// The number of the last one.
    last: u64,
}

impl Said {
    fn push(&mut self, event: Event) {
        self.last += 1;
        if self.kept.len() >= KEPT_NOTICES {
            self.kept.pop_front();
        }
        self.kept.push_back(Notice {
            number: self.last,
            event,
        });
    }
}

/// A lock that a panic elsewhere does not take away: what is behind it is replaced whole.
fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether what is served or sent is marked as replayed: all of a replay instance, whether or not
/// its log is still being read, and anything beside a log connection.
fn marked_replayed(replay_instance: bool, reading_a_log: bool) -> bool {
    replay_instance || reading_a_log
}

/// What the engine's thread has.
struct Running {
    /// The clock of a replay.
    clock: Option<Arc<RunClock>>,
    inputs: Inputs,
    documents: Documents,
    /// By id and name: a connection that is opened anew has another id, and is spoken of afresh.
    states: BTreeMap<(ConnectionId, String), Option<State>>,
    long_said: BTreeSet<(ConnectionId, String)>,
    shared: Arc<Mutex<Shared>>,
    asked: Receiver<Ask>,
    /// How far the GNSS antenna is behind the bow, if the settings say.
    from_bow: Option<f64>,
    /// The active course in the library.
    keeper: Keeper,
    /// When the track gets its next point.
    pace: Pace,
    /// Where the values are kept.
    values: ValuesLog,
    /// The alerts on disk (SPEC-0214).
    alert_log: AlertLog,
    /// What the engine last said of whether they are saved.
    alert_status: Option<Status>,
    /// When the alerts were last given to be saved.
    alerts_kept: Option<Instant>,
    /// Of the times that are written.
    offset: Offset,
    /// The points added before the date was known.
    run: Spans,
    /// Those that are still to be corrected, as (first, last, by how much).
    unmoved: Vec<(i64, i64, i64)>,
    dated: Dated,
    magnetic: magnetic::Store,
    zones: local_time::Zones,
    /// The magnetic models that the inputs have.
    in_force: Arc<magnetic::InForce>,
    /// Where the watch link takes the values, and when they were last given.
    feed: Option<(SyncSender<Vec<Vec<u8>>>, Instant)>,
}

/// How far the correction of this run's times is (SPEC-0156).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dated {
    No,
    /// The points are corrected; the values are still to be told.
    Points(i64),
    Yes,
}

impl Running {
    fn run(&mut self, stop: &AtomicBool) {
        let mut looked = Instant::now();
        while !stop.load(Ordering::Acquire) {
            let answers = self.take_asked();
            self.inputs.run_once();
            self.say_whether_alerts_are_saved();
            let mut said = Said::default();
            self.report_states(&mut said);
            self.report_long_sentences(&mut said);
            if looked.elapsed() >= READ_EVERY {
                self.documents.look(&mut self.inputs, &mut said);
                self.keeper.look(&mut self.inputs);
                self.magnetic.look();
                self.zones.look();
                self.take_models(&mut said);
                looked = Instant::now();
            }
            if let Some(problem) = self.keeper.keep(&self.inputs) {
                said.push(Event::Problem(problem));
            }
            self.log_track(&mut said);
            self.publish(said);
            self.feed_watches();
            answers.into_iter().for_each(|give| give());
        }
        // The clock as it is when the engine stops.
        if !self.inputs.pipeline().alerts().load().is_empty() {
            let transitions = self.inputs.take_transitions();
            self.save_alerts(&transitions);
        }
    }

    /// Gives what changed of the alerts to be saved, with the wall clock time of it.
    fn keep_alerts(&mut self, transitions: &[Transition]) {
        // With alerts on the list the clock is saved now and then as well, so that after a power
        // cut it does not go on from long before.
        let due = self
            .alerts_kept
            .is_some_and(|at| at.elapsed() >= CLOCK_EVERY)
            && !self.inputs.pipeline().alerts().load().is_empty();
        if !transitions.is_empty() || due {
            self.save_alerts(transitions);
        }
    }

    fn save_alerts(&mut self, transitions: &[Transition]) {
        self.alerts_kept = Some(Instant::now());
        let now = self.inputs.now();
        let time = self
            .inputs
            .pipeline()
            .date(now)
            .millis
            .unwrap_or_else(computer_clock);
        let saved = SavedAlerts {
            alerts: self.inputs.pipeline().alerts().load().to_vec(),
            last_id: self.inputs.pipeline().last_alert_id(),
            clock: now,
            time: computer_clock(),
        };
        let history = transitions.iter().map(|transition| Entry {
            time,
            change: transition.change,
            alert: transition.alert.clone(),
        });
        self.alert_log.keep(saved, history);
    }

    /// Raises the caution that the alerts are not saved, and ends it (SPEC-0214).
    fn say_whether_alerts_are_saved(&mut self) {
        let status = self.alert_log.status();
        if self.alert_status.as_ref() != Some(&status) {
            self.inputs.alerts_saved(match &status {
                Status::Saving => None,
                Status::NotSaving(why) => Some(why),
            });
            self.alert_status = Some(status);
        }
    }

    /// Once a second, gives the watch link the values as they are now (SPEC-0234).
    fn feed_watches(&mut self) {
        if !matches!(&self.feed, Some((_, last)) if last.elapsed() >= watches::FEED_EVERY) {
            return;
        }
        let end = self.course_arrivals(None).ok().and_then(|arrivals| {
            let last = arrivals.points.last()?;
            last.distance.zip(last.seconds)
        });
        let view = View::new(self.inputs.pipeline().cell().load(), self.inputs.now())
            .with_course(self.inputs.course().1);
        if let Some((to, last)) = &mut self.feed {
            // A link that is behind misses a second.
            let replayed = marked_replayed(self.clock.is_some(), self.inputs.is_replaying());
            let _ = to.try_send(watches::feed(&view, end, replayed));
            *last = Instant::now();
        }
    }

    /// Gives the inputs the magnetic models in force when they changed, and says what is newly
    /// wrong with a file (SPEC-0174).
    fn take_models(&mut self, said: &mut Said) {
        let now = self.magnetic.in_use();
        if Arc::ptr_eq(&now, &self.in_force) {
            return;
        }
        self.inputs.set_models(now.models());
        if let Some(problem) = now
            .problem()
            .filter(|p| self.in_force.problem().as_ref() != Some(p))
        {
            said.push(Event::Problem(problem));
        }
        self.in_force = now;
    }

    /// Adds a point to the current track when one is due (SPEC-0166), and keeps the values of the
    /// instant (SPEC-0167).
    fn log_track(&mut self, said: &mut Said) {
        let (position, replaying) = (self.inputs.fresh_position(), self.inputs.is_replaying());
        let now = self.inputs.now();
        let at = i64::try_from(now.as_nanos() / 1_000_000).unwrap_or(i64::MAX);
        self.correct(at, said);
        let time = self.inputs.pipeline().date(now).millis;
        let offset = time.map(|time| self.offset.of(time, at));
        let point = self.pace.due(position, replaying, now);
        if point.is_some() {
            self.move_points(said);
        }
        if let Some((position, new_segment)) = point {
            let logged = LoggedPoint { position, time };
            if let Some(problem) = self.keeper.log_point(&logged, new_segment) {
                said.push(Event::Problem(problem));
            }
            if let (Dated::No, Some(row), Some(offset)) =
                (self.dated, self.keeper.last_row(), offset)
            {
                self.run.note(row, offset);
            }
        }
        if let (Some(time), Some(offset)) = (time, offset)
            && !replaying
            && self
                .pace
                .moment_due(position.is_some(), point.is_some(), now)
        {
            let found = values::collect(&self.inputs.pipeline().cell().load(), now);
            if !found.is_empty() {
                self.values.add(time, offset, found);
                self.pace.moment_taken(now);
            }
        }
        for problem in self.values.take_problems() {
            said.push(Event::Problem(problem));
        }
    }

    /// Corrects the points that are still to be; what fails is tried again with the next point.
    fn move_points(&mut self, said: &mut Said) {
        for (first, last, shift) in std::mem::take(&mut self.unmoved) {
            if let Err(problem) = self.keeper.retime_points(first, last, shift) {
                self.unmoved.push((first, last, shift));
                if let Some(problem) = problem {
                    said.push(Event::Problem(problem));
                }
            }
        }
    }

    /// Gives what this run wrote before the satellites said the date its right time, once.
    fn correct(&mut self, at: i64, said: &mut Said) {
        if self.dated == Dated::No
            && let Some(truth) = self.inputs.satellite_date()
        {
            let ahead = truth.saturating_sub(at);
            self.unmoved = self.run.shifts(ahead);
            self.move_points(said);
            self.dated = Dated::Points(ahead);
        }
        if let Dated::Points(ahead) = self.dated
            && self.values.dated(ahead)
        {
            self.dated = Dated::Yes;
        }
    }

    /// Writes the outputs of a connection into its document and applies it (SPEC-0188).
    fn set_outputs(
        &mut self,
        id: &str,
        choice: &OutputChoice,
        client: String,
    ) -> Result<(), OutputRefused> {
        let data = self.documents.data.clone();
        let text = documents::write_outputs(&data, id, choice)?;
        let update = self.documents.files.written(id, text);
        let mut said = Said::default();
        self.documents.apply(update, &mut self.inputs, &mut said);
        said.push(Event::OutputsChanged {
            connection: id.to_owned(),
            client,
        });
        self.publish(said);
        Ok(())
    }

    fn set_display_zone(&mut self, zone: &str) -> Result<(), String> {
        let documents = &mut self.documents;
        local_time::save_display_zone(&documents.data, &self.zones.file(), zone)?;
        documents.display.choice = engine_api::ZoneChoice::Named;
        documents.display.zone_name = Some(zone.to_owned());
        self.publish(Said::default());
        Ok(())
    }

    fn set_anchor(
        &mut self,
        anchor: Option<Position>,
        radius: f64,
        by: String,
    ) -> Result<Placed, AnchorRefused> {
        if !radius_in_range(radius) {
            return Err(AnchorRefused::Radius);
        }
        let (anchor, placed) = match anchor {
            Some(anchor) => (anchor, Placed::Given),
            None => {
                let antenna = self
                    .inputs
                    .fresh_position()
                    .ok_or(AnchorRefused::NoPosition)?;
                let bow = self
                    .from_bow
                    .zip(self.inputs.fresh_heading())
                    .and_then(|(metres, heading)| ahead(antenna, heading, metres));
                bow.map_or((antenna, Placed::AtAntenna), |bow| (bow, Placed::Ahead))
            }
        };
        let watch = Watch {
            anchor,
            radius,
            sector: None,
        };
        self.keep_watch(Some(Saved { watch, by }))?;
        Ok(placed)
    }

    fn set_anchor_radius(&mut self, radius: f64) -> Result<(), AnchorRefused> {
        if !radius_in_range(radius) {
            return Err(AnchorRefused::Radius);
        }
        let mut saved = self
            .documents
            .anchor
            .saved()
            .cloned()
            .ok_or(AnchorRefused::NotWatching)?;
        saved.watch.radius = radius;
        self.keep_watch(Some(saved))
    }

    fn set_anchor_sector(&mut self, sector: Option<AnchorSector>) -> Result<(), AnchorRefused> {
        if sector.is_some_and(|sector| !sector_in_range(sector)) {
            return Err(AnchorRefused::Sector);
        }
        let mut saved = self
            .documents
            .anchor
            .saved()
            .cloned()
            .ok_or(AnchorRefused::NotWatching)?;
        // Kept from 0 to 360, which is what the document holds.
        saved.watch.sector = sector.map(|sector| AnchorSector {
            from: sector.from.rem_euclid(std::f64::consts::TAU),
            to: sector.to.rem_euclid(std::f64::consts::TAU),
        });
        self.keep_watch(Some(saved))
    }

    fn suggest_anchor_radius(
        &mut self,
        rode: f64,
        depth: Option<f64>,
    ) -> Result<AnchorSuggestion, AnchorRefused> {
        let depth = depth
            .or_else(|| self.inputs.fresh_number("environment.depth.belowSurface"))
            .or_else(|| {
                self.inputs
                    .fresh_number("environment.depth.belowTransducer")
            })
            .filter(|depth| depth.is_finite() && *depth > 0.0)
            .ok_or(AnchorRefused::NoDepth)?;
        // The anchor has to reach the bottom in the water there is now.
        if rode <= depth {
            return Err(AnchorRefused::Rode);
        }
        // With no date or no position, no fall can be told.
        let fall = self
            .inputs
            .fresh_position()
            .zip(self.inputs.date_now())
            .map_or(0.0, |(at, now)| {
                crate::charts::fall_ahead(&self.documents.data, at, now)
            });
        let from_bow = self.from_bow;
        let radius = suggested_radius(rode, depth - fall, from_bow).ok_or(AnchorRefused::Rode)?;
        Ok(AnchorSuggestion {
            radius,
            depth,
            fall,
            from_bow,
        })
    }

    fn stop_anchor(&mut self) -> Result<(), AnchorRefused> {
        if !self.documents.anchor.is_there() {
            return Err(AnchorRefused::NotWatching);
        }
        self.keep_watch(None)
    }

    /// Saves the watch and only then keeps it, so that what is on survives a restart.
    fn keep_watch(&mut self, saved: Option<Saved>) -> Result<(), AnchorRefused> {
        let watch = saved.as_ref().map(|saved| saved.watch);
        self.documents
            .anchor
            .save(saved)
            .map_err(|error| AnchorRefused::NotSaved(error.to_string()))?;
        self.inputs.watch_unreadable(false);
        self.inputs.watch(watch);
        Ok(())
    }

    /// Writes or deletes the document of a limit and watches what is then in force (SPEC-0110).
    fn change_limit(
        &mut self,
        name: &str,
        limit: Option<&LimitSetting>,
        client: String,
    ) -> Result<(), LimitRefused> {
        let data = self.documents.data.clone();
        let text = match limit {
            Some(limit) => Some(limits::write(&data, limit)?),
            None => {
                limits::remove(&data, name)?;
                None
            }
        };
        let update = self.documents.limits.put(name, text);
        let mut said = Said::default();
        self.documents
            .apply_limits(update, &mut self.inputs, &mut said);
        said.push(Event::LimitsChanged {
            limit: name.to_owned(),
            client,
        });
        self.publish(said);
        Ok(())
    }

    /// Does what clients have asked since the last time, before the tick that carries it on.
    fn take_asked(&mut self) -> Vec<Answer> {
        let mut answers = Vec::new();
        let asked: Vec<Ask> = self.asked.try_iter().collect();
        for ask in asked {
            answers.push(match ask {
                Ask::SetOutputs(id, choice, client, to) => {
                    answer(to, self.set_outputs(&id, &choice, client))
                }
                Ask::SetLimit(limit, client, to) => {
                    let done = self.change_limit(&limit.name, Some(&limit), client);
                    answer(to, done)
                }
                Ask::RemoveLimit(name, client, to) => {
                    answer(to, self.change_limit(&name, None, client))
                }
                Ask::Acknowledge(id, client, to) => {
                    answer(to, self.inputs.acknowledge(id, &client))
                }
                Ask::Silence(id, client, to) => answer(to, self.inputs.silence(id, &client)),
                Ask::SetAnchor(anchor, radius, client, to) => {
                    answer(to, self.set_anchor(anchor, radius, client))
                }
                Ask::SetAnchorRadius(radius, to) => answer(to, self.set_anchor_radius(radius)),
                Ask::SetAnchorSector(sector, to) => answer(to, self.set_anchor_sector(sector)),
                Ask::SuggestAnchorRadius(rode, depth, to) => {
                    answer(to, self.suggest_anchor_radius(rode, depth))
                }
                Ask::StopAnchor(to) => answer(to, self.stop_anchor()),
                Ask::DisplayZone(zone, to) => answer(to, self.set_display_zone(&zone)),
                Ask::Course(op, to) => answer(to, self.keeper.act(op, &mut self.inputs)),
                Ask::RaiseMob(client, to) => answer(to, self.inputs.raise_mob(&client)),
                Ask::EndAlert(id, client, to) => answer(to, self.inputs.end_alert(id, &client)),
                Ask::Position(fix, to) => answer(to, self.inputs.app_position(&fix)),
                Ask::Models(to) => {
                    let mut said = Said::default();
                    self.take_models(&mut said);
                    self.publish(said);
                    answer(to, ())
                }
                Ask::Track(of, from, until, to) => {
                    let history = self.inputs.pipeline().history();
                    answer(to, history.track(of, from, until))
                }
                Ask::Values(path, from, until, to) => {
                    let history = self.inputs.pipeline().history();
                    answer(to, history.values(&path, from, until))
                }
                Ask::Route(id, to) => answer(to, self.saved_route(&id)),
                Ask::CourseArrivals(speed, to) => answer(to, self.course_arrivals(speed)),
                Ask::CoursePositions(times, speed, to) => {
                    answer(to, self.course_positions(&times, speed))
                }
                Ask::Known(of, at, to) => {
                    let now = self.inputs.now();
                    answer(to, self.inputs.pipeline().history().known(of, at, now))
                }
            });
        }
        answers
    }

    /// Gives the handle the connections as they are and what was said since the last time, together,
    /// so that a client that sees the engine finished has all of it.
    fn publish(&mut self, said: Said) {
        let connections = self.connections();
        let outputs = self.inputs.outputs(self.documents.files.in_force());
        let transitions = self.inputs.take_transitions();
        self.keep_alerts(&transitions);
        let mut shared = lock(&self.shared);
        for notice in said.kept {
            shared.said.push(notice.event);
        }
        shared.keep(transitions);
        shared.anchor = self.documents.anchor.saved().map(|saved| AnchorWatch {
            anchor: saved.watch.anchor,
            sector: saved.watch.sector,
            radius: saved.watch.radius,
            by: saved.by.clone(),
            distance: self.inputs.anchor_distance(),
        });
        let (saved_course, course) = self.inputs.course();
        shared.course = course;
        shared.arrival = saved_course.and_then(|saved| saved.points.last().map(|p| p.position));
        shared.position = match self.inputs.fresh_position() {
            Some(position) => Some((position, true)),
            None => shared.position.map(|(position, _)| (position, false)),
        };
        shared.display = self.documents.display.clone();
        shared.dates = self.inputs.pipeline().dates().clone();
        shared.connections = connections;
        shared.outputs = outputs;
        shared.limits.clone_from(&self.documents.limits_in_force);
        shared.finished = self.inputs.is_finished();
        // A replay that has ended holds what it last had.
        if shared.finished
            && let Some(clock) = &self.clock
        {
            clock.set_paused(true);
        }
    }

    fn connections(&self) -> Vec<Connection> {
        let statuses = self.inputs.pipeline().statuses();
        self.inputs
            .connections()
            .into_iter()
            .map(|(id, name)| {
                let index = usize::from(id);
                let status = statuses.get(index).cloned().unwrap_or_default();
                Connection {
                    state: status.state.map(link_state),
                    down: status.down.map(down_reason),
                    lines: status.lines,
                    used: status.used,
                    not_text: status.not_text,
                    invalid: status.invalid,
                    unsupported: status.unsupported,
                    no_values: status.no_values,
                    incomplete: status.incomplete,
                    dropped: self.inputs.dropped(index),
                    over_standard: self.inputs.over_standard(index),
                    crowded: status.crowded,
                    refused: self.inputs.refused(&name),
                    name,
                }
            })
            .collect()
    }

    /// Says when a connection goes down and why.
    fn report_states(&mut self, said: &mut Said) {
        let statuses = self.inputs.pipeline().statuses();
        let open = self.inputs.connections();
        self.states.retain(|key, _| open.contains(key));
        for key in open {
            let Some(status) = statuses.get(usize::from(key.0)) else {
                continue;
            };
            if self.states.get(&key).copied().flatten() != status.state {
                if let Some(State::Disconnected(reason)) = status.state {
                    said.push(Event::Disconnected {
                        connection: key.1.clone(),
                        reason: down_reason(reason),
                    });
                }
                self.states.insert(key, status.state);
            }
        }
    }

    /// Says once for each connection that its sender breaks the standard's length (SPEC-0029).
    fn report_long_sentences(&mut self, said: &mut Said) {
        let open = self.inputs.connections();
        self.long_said.retain(|key| open.contains(key));
        for key in open {
            if self.inputs.over_standard(usize::from(key.0)) > 0 && !self.long_said.contains(&key) {
                said.push(Event::OverStandardLength {
                    connection: key.1.clone(),
                });
                self.long_said.insert(key);
            }
        }
    }
}

fn link_state(state: State) -> LinkState {
    match state {
        State::Connecting => LinkState::Connecting,
        State::Connected => LinkState::Connected,
        State::Locked(speed) => LinkState::Locked(speed),
        State::NoSignal => LinkState::NoSignal,
        State::Disconnected(reason) => LinkState::Disconnected(down_reason(reason)),
        State::Ended => LinkState::Ended,
    }
}

fn down_reason(reason: Reason) -> DownReason {
    match reason {
        Reason::OpenFailed(kind) => DownReason::OpenFailed(kind),
        Reason::Closed => DownReason::Closed,
        Reason::ReadFailed(kind) => DownReason::ReadFailed(kind),
        Reason::Silent => DownReason::Silent,
    }
}

/// The connection documents of the data directory, and what was last said about them.
struct Documents {
    data: PathBuf,
    files: Files,
    recordings: recording::documents::Files,
    actions: actions::documents::Files,
    anchor: anchor::Document,
    /// Whether the action documents could not be read, which was said.
    no_actions: bool,
    /// The ids of the connections, which recordings name.
    connections: Vec<String>,
    /// Whether the connections have been read once.
    settled: bool,
    /// Whether the recording documents could not be read, which was said.
    unreadable: bool,
    /// What could not be read or opened the last time, so that it is said once.
    failed: BTreeSet<String>,
    limits: limits::Files,
    /// Whether the limit documents could not be read, which was said.
    no_limits: bool,
    /// The limits in force, as clients read them.
    limits_in_force: Vec<LimitSetting>,
    registry: ::config::Registry,
    /// The limits of the alarms in force, and what was wrong with their file the last time.
    alarm_limits: Limits,
    alert_times: Times,
    alarm_problems: BTreeSet<String>,
    /// The display zone in force, and what was wrong with its file the last time.
    display: Display,
    display_problems: BTreeSet<String>,
}

impl Documents {
    fn new(data: PathBuf, registry: ::config::Registry) -> Self {
        let anchor = anchor::Document::new(data.clone());
        Self {
            data,
            files: Files::default(),
            recordings: recording::documents::Files::default(),
            actions: actions::documents::Files::default(),
            anchor,
            limits: limits::Files::default(),
            no_limits: false,
            limits_in_force: Vec::new(),
            registry,
            alarm_limits: Limits::default(),
            alert_times: Times::default(),
            alarm_problems: BTreeSet::new(),
            display: Display::default(),
            display_problems: BTreeSet::new(),
            no_actions: false,
            connections: Vec::new(),
            settled: false,
            unreadable: false,
            failed: BTreeSet::new(),
        }
    }

    /// Reads the directory and makes the connections what it says. A directory that cannot be read
    /// leaves them as they are.
    fn look(&mut self, inputs: &mut Inputs, said: &mut Said) {
        let failed = match read_directory(&self.data) {
            Ok(reading) => {
                let update = self.files.update(reading);
                self.follow(update, inputs, said)
            }
            Err(error) => vec![format!("{}: {error}", self.data.display())],
        };
        self.say_failed(failed, said);
        self.look_at_recordings(inputs, said);
        self.look_at_actions(inputs, said);
        self.look_at_limits(inputs, said);
        self.look_at_alarm_limits(inputs, said);
        self.look_at_display(said);
        let update = self.anchor.look();
        if let Some(problem) = update.problem {
            said.push(Event::Problem(problem));
        }
        inputs.watch_unreadable(update.unreadable);
        inputs.watch(update.saved.map(|saved| saved.watch));
        for problem in inputs.take_device_problems() {
            said.push(Event::Problem(problem));
        }
    }

    /// Makes the connections what a reading says, and gives what could not be opened.
    fn follow(&mut self, update: Update, inputs: &mut Inputs, said: &mut Said) -> Vec<String> {
        update
            .problems
            .iter()
            .for_each(|problem| said.push(Event::Problem(problem.clone())));
        self.connections = update.connections.iter().map(|c| c.id.clone()).collect();
        // Once, on the first reading: what was restored of a connection that is gone has no one
        // left to end it. A document that cannot be read may be that connection, so then nothing is.
        if !std::mem::replace(&mut self.settled, true) && update.problems.is_empty() {
            let configured = update
                .connections
                .iter()
                .flat_map(crate::inputs::documents::Connection::names)
                .collect();
            inputs.settle_restored(&configured);
        }
        inputs.apply(&update.connections)
    }

    /// Makes the connections what they are now, without waiting for the next look.
    fn apply(&mut self, update: Update, inputs: &mut Inputs, said: &mut Said) {
        let failed = self.follow(update, inputs, said);
        self.say_failed(failed, said);
    }

    fn say_failed(&mut self, failed: Vec<String>, said: &mut Said) {
        for new in failed.iter().filter(|f| !self.failed.contains(*f)) {
            said.push(Event::Problem(new.clone()));
        }
        self.failed = failed.into_iter().collect();
    }

    /// Reads the limit documents (SPEC-0110). A folder that cannot be read leaves them as they are.
    fn look_at_limits(&mut self, inputs: &mut Inputs, said: &mut Said) {
        match read_folder(&self.data, limits::DIRECTORY) {
            Ok(reading) => {
                let update = self.limits.update(reading);
                self.apply_limits(update, inputs, said);
                self.no_limits = false;
            }
            Err(error) => {
                if !self.no_limits {
                    said.push(Event::Problem(format!("{}: {error}", limits::DIRECTORY)));
                    self.no_limits = true;
                }
                inputs.limits_unreadable(&[], true);
            }
        }
        inputs
            .take_limit_problems()
            .iter()
            .for_each(|problem| said.push(Event::Problem(problem.clone())));
    }

    fn apply_limits(&mut self, update: limits::Update, inputs: &mut Inputs, said: &mut Said) {
        update
            .problems
            .iter()
            .for_each(|problem| said.push(Event::Problem(problem.clone())));
        self.limits_in_force = update.limits.iter().map(limits::setting).collect();
        inputs.set_limits(&update.limits);
        inputs.limits_unreadable(&update.unread, false);
    }

    /// Follows the display zone as its file changes (SPEC-0155).
    fn look_at_display(&mut self, said: &mut Said) {
        let (display, problems) =
            config::display_zone(&self.registry, &self.data, self.display.clone());
        for new in problems
            .iter()
            .filter(|p| !self.display_problems.contains(*p))
        {
            said.push(Event::Problem(new.clone()));
        }
        self.display_problems = problems.into_iter().collect();
        self.display = display;
    }

    /// Follows the limits of the alarms as their file changes (SPEC-0108).
    fn look_at_alarm_limits(&mut self, inputs: &mut Inputs, said: &mut Said) {
        let (limits, problems) =
            config::alarm_limits(&self.registry, &self.data, self.alarm_limits);
        for new in problems
            .iter()
            .filter(|p| !self.alarm_problems.contains(*p))
        {
            said.push(Event::Problem(new.clone()));
        }
        self.alarm_problems = problems.into_iter().collect();
        self.alarm_limits = limits;
        inputs.set_alarm_limits(limits);
        self.alert_times = config::alert_times(&self.registry, &self.data, self.alert_times);
        inputs.set_alert_times(self.alert_times);
    }

    /// Reads the rule documents and makes the actions what they say. A folder that cannot be read
    /// leaves them as they are; at the start those are the built-in rules.
    fn look_at_actions(&mut self, inputs: &mut Inputs, said: &mut Said) {
        let Some(service) = inputs.actions() else {
            return;
        };
        match read_folder(&self.data, actions::documents::DIRECTORY) {
            Ok(reading) => {
                let update = self.actions.update(reading);
                update
                    .problems
                    .iter()
                    .for_each(|problem| said.push(Event::Problem(problem.clone())));
                service.configure(update.rules);
                self.no_actions = false;
            }
            Err(error) => {
                if !self.no_actions {
                    said.push(Event::Problem(format!(
                        "{}: {error}",
                        actions::documents::DIRECTORY
                    )));
                    self.no_actions = true;
                    service.configure(
                        self.actions
                            .update(actions::documents::Reading::new())
                            .rules,
                    );
                }
            }
        }
        service
            .take_problems()
            .iter()
            .for_each(|problem| said.push(Event::Problem(problem.clone())));
    }

    /// Reads the recording documents and makes the recorder what they say. A folder that cannot be
    /// read leaves it as it is.
    fn look_at_recordings(&mut self, inputs: &mut Inputs, said: &mut Said) {
        let Some(recorder) = inputs.recorder() else {
            return;
        };
        match read_folder(&self.data, recording::documents::DIRECTORY) {
            Ok(reading) => {
                let update = self.recordings.update(reading, &self.connections);
                update
                    .problems
                    .iter()
                    .for_each(|problem| said.push(Event::Problem(problem.clone())));
                recorder.configure(&update.recordings);
                self.unreadable = false;
            }
            Err(error) => {
                if !self.unreadable {
                    said.push(Event::Problem(format!(
                        "{}: {error}",
                        recording::documents::DIRECTORY
                    )));
                    self.unreadable = true;
                }
            }
        }
        recorder
            .take_problems()
            .iter()
            .for_each(|problem| said.push(Event::Problem(problem.clone())));
    }
}

#[cfg(test)]
mod tests;

impl Handle {
    /// Makes this the handle of a replay instance that works in `scratch`.
    pub(crate) fn replaying(mut self, scratch: Scratch) -> Self {
        self.replayed = Some(scratch);
        self
    }
}
