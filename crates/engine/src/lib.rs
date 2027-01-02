//! Engine: assembles the engine services behind the engine API.
//!
//! [`start`] gives a [`Handle`] that implements [`engine_api::Engine`]; everything a client reads goes
//! through `engine-api`. [`replay`] gives one that replays a log beside it (SPEC-0238). Heads may depend on this crate only to start an in-process engine or to
//! open the library of a data directory.
//!
//! Acknowledging and silencing alerts are [`engine_api::Safety`], which [`Handle::safety`] gives. A
//! client that holds only the [`engine_api::Engine`] cannot (SPEC-0104):
//!
//! ```compile_fail,E0599
//! use engine_api::{AlertId, Engine, Safety};
//!
//! fn take(engine: &dyn Engine) {
//!     let _ = engine.acknowledge(AlertId(1));
//! }
//! ```
//!
//! ```compile_fail,E0599
//! use engine_api::{AlertId, Engine, Safety};
//!
//! fn quieten(engine: &dyn Engine) {
//!     let _ = engine.silence(AlertId(1));
//! }
//! ```

mod actions;
mod active_course;
mod alert_log;
mod anchor;
mod charts;
mod config;
mod copies;
mod data_directory;
mod download;
mod forecast;
mod handle;
mod inputs;
mod jobs;
mod limits;
mod local_time;
mod magnetic;
mod mailbox;
mod recording;
mod reference;
mod replay;
mod routing_profiles;
mod signal_k;
mod sun;
mod tides;
mod track_log;
mod values;
mod watches;
mod world;
mod zone_map;

use std::path::{Path, PathBuf};

use engine_api::{
    ForecastChange, ForecastError, ForecastRead, LibraryChange, LibraryError, LibraryRead,
    SunTimes, TideChange, TideError, TideRead,
};

pub use actions::SoundPlayer;
pub use handle::{ClientSafety, Handle, start, start_with_player};
pub use replay::replay;

/// The waypoints and routes of a data directory (SPEC-0103), made when there are none. It starts no
/// connection, and works beside an engine that runs on the same directory.
///
/// # Errors
///
/// When the library cannot be read; it is left as it is.
pub fn library(
    data: &Path,
) -> Result<impl LibraryRead + LibraryChange + std::fmt::Debug + use<>, LibraryError> {
    database::library::Library::open(data).map(|library| library.with_times(local_time::at_data))
}

/// The forecasts of a data directory (SPEC-0220), made when there are none. It starts no
/// connection, and works beside an engine that runs on the same directory.
///
/// # Errors
///
/// When the store cannot be read; it is left as it is.
pub fn forecasts(
    data: &Path,
) -> Result<impl ForecastRead + ForecastChange + std::fmt::Debug + use<>, ForecastError> {
    forecast::Forecasts::open(data)
}

/// Dawn, sunrise, sunset and dusk (SPEC-0304). The data directory is read only for a time that is
/// not given in UTC.
pub fn sun_times(data: &Path) -> impl SunTimes + std::fmt::Debug + use<> {
    sun::Sun::new(data)
}

/// The tide stations of a data directory (SPEC-0256), made when there are none. It starts no
/// connection, and works beside an engine that runs on the same directory.
///
/// # Errors
///
/// When the store cannot be read; it is left as it is.
pub fn tides(
    data: &Path,
) -> Result<impl TideRead + TideChange + std::fmt::Debug + use<>, TideError> {
    tides::Tides::open(data)
}

/// Reads NOAA's answers about tide stations, for the fuzz target (SPEC-0256).
#[doc(hidden)]
pub fn fuzz_tide_documents(bytes: &[u8]) {
    tides::noaa::fuzz(bytes);
}

/// Reads an Open Waters database file, for the fuzz target (SPEC-0257).
#[doc(hidden)]
pub fn fuzz_tide_database(bytes: &[u8]) {
    let _ = tides::openwaters::stations(bytes, |_| true);
}

/// The download jobs of a data directory (SPEC-0263), made when there are none. A running engine
/// runs those that are due; without one, [`engine_api::JobChange::run_due`] does.
///
/// # Errors
///
/// When the store cannot be read; it is left as it is.
pub fn jobs(
    data: &Path,
) -> Result<
    impl engine_api::JobRead + engine_api::JobChange + std::fmt::Debug + use<>,
    engine_api::JobError,
> {
    jobs::Queue::open(data)
}

/// [`jobs`], for a client that came with a world map and gives its path, as to [`world_map`]: the
/// job that fetches a newer one counts it as held (SPEC-0292).
///
/// # Errors
///
/// When the store cannot be read; it is left as it is.
pub fn jobs_beside(
    data: &Path,
    bundled: &Path,
) -> Result<
    impl engine_api::JobRead + engine_api::JobChange + std::fmt::Debug + use<>,
    engine_api::JobError,
> {
    jobs::Queue::open(data).map(|queue| queue.with_bundled(Some(bundled.to_owned())))
}

/// Makes a data directory, for its owner only (SPEC-0311, criterion 15); one that is there is left
/// as it is.
///
/// # Errors
///
/// When it cannot be made.
pub fn private_directory(data: &Path) -> std::io::Result<()> {
    secrets::private_directory(data)
}

/// The mail account of a data directory (SPEC-0287). Reading it starts no connection.
#[must_use]
pub fn mail(
    data: &Path,
) -> impl engine_api::MailRead + engine_api::MailChange + std::fmt::Debug + use<> {
    mailbox::Mail::new(data)
}

/// Reads an ECMWF index, for the fuzz target (SPEC-0222).
#[doc(hidden)]
pub fn fuzz_forecast_index(bytes: &[u8]) {
    forecast::ecmwf::read_index(bytes);
}

/// The charts of a data directory (SPEC-0191), as `chart-compiler` compiled them; none when it has
/// compiled none. It starts no connection, and works beside an engine or a compiler that runs on
/// the same directory.
///
/// # Errors
///
/// When the chart store cannot be read; it is left as it is.
pub fn charts(
    data: &Path,
) -> Result<
    impl engine_api::ChartRead
    + engine_api::ChartPictures
    + engine_api::ChartMeshes
    + engine_api::ProfileRead
    + std::fmt::Debug
    + use<>,
    engine_api::ChartQueryError,
> {
    charts::Charts::open(data)
}

/// The world map of a data directory (SPEC-0286): the downloaded one, or the one that came with
/// the program, whichever was built later. `bundled` is that file; none means `world-map.bin`
/// beside the program that calls this. It starts no connection.
pub fn world_map(
    data: &Path,
    bundled: Option<&Path>,
) -> impl engine_api::WorldMapRead + std::fmt::Debug + use<> {
    world::WorldMaps::open(data, bundled)
}

/// Adding and removing the charts of a data directory (SPEC-0198). `compiler` is the
/// `chart-compiler` program; none means the one beside the program that calls this.
pub fn chart_library(
    data: &Path,
    compiler: Option<&Path>,
) -> impl engine_api::ChartChange + std::fmt::Debug + use<> {
    charts::library::Library::new(data, compiler)
}

/// The values kept with the track in a data directory (SPEC-0167). It starts no connection,
/// changes nothing, and works beside an engine that writes them.
pub fn values(data: &Path) -> impl engine_api::KeptValues + std::fmt::Debug + use<> {
    values::Kept::new(data)
}

/// The history of the alerts of a data directory (SPEC-0214). It starts no connection, changes
/// nothing, and works beside an engine that writes it.
pub fn alert_history(data: &Path) -> impl engine_api::AlertHistory + std::fmt::Debug + use<> {
    alert_log::History::new(data)
}

/// The reference of every setting and document field (SPEC-0250). It needs no data directory.
pub fn reference() -> impl engine_api::ReferenceRead + std::fmt::Debug {
    reference::Reference
}

/// The magnetic variation at any place and date (SPEC-0148), from the model of a data directory. It
/// starts no connection unless asked to fetch a newer model (SPEC-0174). A model file there that is
/// not used is in [`engine_api::Magnetic::problem`].
pub fn magnetic(
    data: &Path,
) -> impl engine_api::Magnetic + engine_api::MagneticUpdate + std::fmt::Debug + use<> {
    magnetic::Store::load(data).0
}

/// Local time for a data directory (SPEC-0155), with no connection started: the display zone of its
/// settings, the arrival of its saved course, and the time at any place.
///
/// # Errors
///
/// When the directory is not one.
pub fn local_times(
    data: &Path,
) -> Result<
    impl engine_api::LocalTimes
    + engine_api::ZoneMaps
    + engine_api::ZoneUpdate
    + std::fmt::Debug
    + use<>,
    String,
> {
    local_time::Standalone::open(data)
}

/// The serial ports of this computer, for a settings page (SPEC-0090).
pub use transport::serial::ports as serial_ports;

/// The user's data directory on this platform (SPEC-0076); `None` when the environment does not say
/// where it could be. It is not made.
pub fn default_directory() -> Option<PathBuf> {
    data_directory::default_directory(data_directory::Platform::CURRENT, |name| {
        std::env::var_os(name)
    })
}

/// Entry points for the fuzz targets of the documents. Not part of the contract.
#[doc(hidden)]
pub mod fuzz {
    /// Reads the SHA-256 published beside a file (SPEC-0292).
    pub fn published_hash(bytes: &[u8]) {
        let _ = crate::download::published::hash_in(bytes);
    }

    /// Reads a connection document.
    pub fn connection_file(id: &str, text: &str) {
        let _ = crate::inputs::documents::read(id, text);
    }

    /// Reads a recording document.
    pub fn recording_file(id: &str, text: &str) {
        let _ = crate::recording::documents::read(id, text);
    }

    /// Corrects the times in bytes as a recorded file (SPEC-0156).
    pub fn recorded_file(bytes: &[u8]) {
        crate::recording::redate::fuzz(bytes);
    }

    /// Reads the document of the anchor watch.
    pub fn anchor_file(text: &str) {
        let _ = crate::anchor::read(text);
    }

    /// Reads a limit document.
    pub fn limit_file(name: &str, text: &str) {
        let _ = crate::limits::read(name, text);
    }

    /// Reads a rule document of the actions.
    pub fn action_file(id: &str, text: &str) {
        let _ = crate::actions::documents::read(id, text);
    }
}
