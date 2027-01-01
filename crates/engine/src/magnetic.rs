//! The magnetic models in force (SPEC-0148), following their files, and fetching a newer one
//! (SPEC-0174).

use std::ffi::OsString;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use engine_api::JobRequest;
use engine_api::{
    Magnetic, MagneticError, MagneticModel, MagneticUpdate, ModelKind, ModelUpdateError,
    ModelUpdated, When,
};
use geodesy::magnetic::{Date, LegCourse, Model, Models, Variation};
use geodesy::{Distance, Leg, Position};

use crate::download;

/// The file of a newer model in the data directory.
pub const FILE: &str = "WMM.COF";
/// The file of a high resolution model there.
pub const HIGH_FILE: &str = "WMMHR.COF";
/// The degree of the standard model; a high resolution one is higher.
const STANDARD_DEGREE: usize = 12;
/// Twice the file of a degree 133 model.
const MOST_BYTES: u64 = 1_048_576;
/// Where the models are published (SPEC-0174): the assets of a fixed release of the repository, the
/// number being that of the file format.
const PUBLISHED: &str = concat!(
    env!("CARGO_PKG_REPOSITORY"),
    "/releases/download/magnetic-v1"
);

/// Whether the model comes before the instruments, by the value of the setting.
pub fn model_first(source: Option<&str>) -> bool {
    source != Some("instruments")
}

/// The models to use: `built_in` and those of the files of the data directory, each for the dates of
/// its years. Of one epoch the higher degree answers, then a file before a built-in model. With what
/// is wrong with a file that cannot be read, or that `built_in` has a later release of.
pub fn load(directory: &Path, built_in: Models) -> (Models, Option<String>) {
    let (files, mut problems) = match model_files(directory) {
        Ok(files) => (files, Vec::new()),
        Err(error) => (Vec::new(), vec![error.to_string()]),
    };
    let mut found = Vec::new();
    for (name, ..) in files {
        let shown = name.to_string_lossy();
        match read(&directory.join(&name)) {
            // Removed since it was listed.
            Ok(None) => {}
            Ok(Some((model, _))) if built_in.supersedes(&model) => {
                problems.push(format!("{shown}: older than the built-in model"));
            }
            Ok(Some((model, _))) => found.push((model, name == FILE || name == HIGH_FILE)),
            Err(why) => problems.push(format!("{shown}: {why}")),
        }
    }
    // The one that is to answer comes last: one without a release date before those with one.
    found.sort_by(|(a, a_usual), (b, b_usual)| {
        a.epoch().total_cmp(&b.epoch()).then_with(|| {
            (a.degree(), a.released(), a_usual).cmp(&(b.degree(), b.released(), b_usual))
        })
    });
    let models = found
        .into_iter()
        .fold(built_in, |models, (model, _)| models.with(model));
    let problem = (!problems.is_empty()).then(|| problems.join("; "));
    (models, problem)
}

/// The name, size and time of change of each model file: what says that they changed.
type Files = Vec<(OsString, u64, Option<SystemTime>)>;

/// The model files of the data directory, those named `WMM*.COF`, by name.
fn model_files(directory: &Path) -> std::io::Result<Files> {
    let entries = match std::fs::read_dir(directory) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut files = Files::new();
    for entry in entries {
        let name = entry?.file_name();
        let bytes = name.as_encoded_bytes();
        if bytes.starts_with(b"WMM") && bytes.ends_with(b".COF") {
            // What cannot be looked at is listed all the same, and reading it says why.
            let held = std::fs::metadata(directory.join(&name)).ok();
            let size = held.as_ref().map_or(0, std::fs::Metadata::len);
            files.push((name, size, held.and_then(|held| held.modified().ok())));
        }
    }
    files.sort();
    Ok(files)
}

/// The model of a file and the bytes it was read from, `None` when there is no file.
fn read(path: &Path) -> Result<Option<(Model, Vec<u8>)>, String> {
    let mut bytes = Vec::new();
    // Only a regular file: opening a pipe would wait for someone to write to it.
    let read = std::fs::metadata(path).and_then(|held| {
        if !held.is_file() {
            return Err(std::io::Error::other("not a regular file"));
        }
        std::fs::File::open(path)?
            .take(MOST_BYTES + 1)
            .read_to_end(&mut bytes)
    });
    match read {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
        Ok(_) if bytes.len() as u64 > MOST_BYTES => Err("too long for a model".to_owned()),
        Ok(_) => Model::read(&bytes)
            .map(|model| Some((model, bytes)))
            .map_err(|error| error.to_string()),
    }
}

/// The models in force as clients ask them.
#[derive(Debug)]
pub struct InForce {
    models: Models,
    problem: Option<String>,
}

impl InForce {
    /// What [`load`] found.
    pub fn new((models, problem): (Models, Option<String>)) -> Self {
        Self { models, problem }
    }

    /// What the data directory holds now.
    fn load(data: &Path) -> Self {
        Self::new(load(data, Models::built_in().unwrap_or_default()))
    }

    /// The models, to compute with.
    pub fn models(&self) -> Models {
        self.models.clone()
    }
}

impl InForce {
    pub fn model(&self, date: Date) -> Option<MagneticModel> {
        self.models.on(date).map(described)
    }

    pub fn problem(&self) -> Option<String> {
        self.problem.clone()
    }

    pub fn variation(&self, position: Position, date: Date) -> Result<Variation, MagneticError> {
        self.models
            .on(date)
            .ok_or(MagneticError::NoModel)?
            .variation(position, Distance::ZERO, date)
            .map_err(MagneticError::NoVariation)
    }

    pub fn course_at(
        &self,
        leg: &Leg,
        distance: Distance,
        date: Date,
    ) -> Result<LegCourse, MagneticError> {
        self.models
            .on(date)
            .ok_or(MagneticError::NoModel)?
            .course_at(leg, distance, Distance::ZERO, date)
            .map_err(MagneticError::NoCourse)
    }
}

/// The date of an instant in milliseconds since 1970.
pub fn date_of(millis: i64) -> Date {
    Date::from_unix_seconds(millis.div_euclid(1000))
}

fn described(model: &Model) -> MagneticModel {
    MagneticModel {
        name: model.name().to_owned(),
        valid_until: model.valid_until(),
    }
}

/// The models of a data directory, which change with its files while they are asked.
#[derive(Debug, Clone)]
pub struct Store {
    in_use: Arc<Mutex<Arc<InForce>>>,
    /// The files as they were when `in_use` was read, held while it is read again.
    seen: Arc<Mutex<Files>>,
    data: PathBuf,
    /// Where an update fetches from, and whether only HTTPS is followed.
    from: (String, bool),
    /// Held while an update runs, so that two do not write or apply at once.
    updating: Arc<Mutex<()>>,
}

impl Store {
    /// The models of a data directory, and what is wrong with a file there that is not used.
    pub fn load(data: &Path) -> (Self, Option<String>) {
        // Listed before it is read, so that a change meanwhile is seen at the next look.
        let seen = model_files(data).unwrap_or_default();
        let in_use = InForce::load(data);
        let problem = in_use.problem.clone();
        let store = Self {
            in_use: Arc::new(Mutex::new(Arc::new(in_use))),
            seen: Arc::new(Mutex::new(seen)),
            data: data.to_owned(),
            from: (PUBLISHED.to_owned(), true),
            updating: Arc::default(),
        };
        (store, problem)
    }

    /// Reads the files again when they are not as they were, so that what another process wrote
    /// is in force.
    pub fn look(&self) {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let files = model_files(&self.data).unwrap_or_default();
        if files != *seen {
            self.read_again(&mut seen, files);
        }
    }

    /// Reads the files, which were listed as `files`, and takes them into use.
    fn read_again(&self, seen: &mut Files, files: Files) -> Arc<InForce> {
        let read = Arc::new(InForce::load(&self.data));
        *self.in_use.lock().unwrap_or_else(PoisonError::into_inner) = Arc::clone(&read);
        *seen = files;
        read
    }

    /// Fetches from another address, as the tests do.
    #[cfg(test)]
    pub(crate) fn fetching_from(mut self, address: String, https_only: bool) -> Self {
        self.from = (address, https_only);
        self
    }

    /// What is in force now; another one after each change.
    pub fn in_use(&self) -> Arc<InForce> {
        Arc::clone(&self.in_use.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// [`Store::update_and`] asked for by hand, kept as a job while it runs (SPEC-0268).
    pub fn update_by_hand(
        &self,
        kind: ModelKind,
        today: Date,
        apply: impl FnOnce(Models),
    ) -> Result<ModelUpdated, ModelUpdateError> {
        crate::jobs::tracked(
            &self.data,
            &JobRequest::MagneticModel(kind),
            |watch| {
                watch(0, 1);
                self.update_and(kind, today, apply)
            },
            crate::jobs::model_ended,
        )
    }

    /// Fetches a published model, checks it whole, saves it and uses it (SPEC-0174). `today` is
    /// the date whose model the result names. `apply` is given the models when they change, before another update can start.
    pub fn update_and(
        &self,
        kind: ModelKind,
        today: Date,
        apply: impl FnOnce(Models),
    ) -> Result<ModelUpdated, ModelUpdateError> {
        let _one = self.updating.lock().unwrap_or_else(PoisonError::into_inner);
        let (name, stem, high) = match kind {
            ModelKind::Standard => (FILE, "WMM", false),
            ModelKind::High => (HIGH_FILE, "WMMHR", true),
        };
        let address = format!("{}/{name}", self.from.0);
        let path = self.data.join(name);
        let published =
            download::published::of(&address, self.from.1).map_err(ModelUpdateError::Fetch)?;
        // Nothing is fetched that is here already (SPEC-0292).
        let with_program = (!high).then_some(Model::BUILT_IN_FILE);
        let sound = |bytes: &[u8]| Model::read(bytes).is_ok();
        if published.is_some_and(|wanted| {
            download::published::held(&wanted, &path, MOST_BYTES, sound, with_program)
        }) {
            return Ok(ModelUpdated::UpToDate);
        }
        let bytes =
            download::fetch(&address, self.from.1, MOST_BYTES).map_err(ModelUpdateError::Fetch)?;
        if published.is_some_and(|wanted| download::published::hash(&bytes) != wanted) {
            return Err(ModelUpdateError::Refused(
                "it does not have the published SHA-256".to_owned(),
            ));
        }
        let found =
            Model::read(&bytes).map_err(|error| ModelUpdateError::Refused(error.to_string()))?;
        if (found.degree() > STANDARD_DEGREE) != high {
            return Err(ModelUpdateError::Refused(format!(
                "a model of degree {}",
                found.degree()
            )));
        }
        // A file that cannot be read is no model to compare with: it is replaced.
        let there = read(&path);
        let built_in = Model::built_in().ok();
        let held = there.as_ref().ok().and_then(Option::as_ref);
        let replaced = [held.map(|(model, _)| model), built_in.as_ref()];
        if replaced
            .into_iter()
            .flatten()
            .any(|held| found.older_than(held))
        {
            return Err(ModelUpdateError::Older);
        }
        let same = match &there {
            Ok(Some((held, _))) => *held == found,
            Ok(None) => built_in.as_ref() == Some(&found),
            Err(_) => false,
        };
        if same {
            return Ok(ModelUpdated::UpToDate);
        }
        // A file of earlier years stays, under its epoch (SPEC-0174 criterion 10), unless a later
        // release of it is kept already. It is the bytes that were judged that are kept.
        let kept = held
            .filter(|(held, _)| held.epoch() < found.epoch())
            .map(|(held, bytes)| {
                let path = self.data.join(format!("{stem}-{}.COF", held.epoch()));
                (path, held, bytes)
            })
            .filter(|(path, held, _)| {
                !matches!(read(path), Ok(Some((already, _))) if held.older_than(&already))
            });
        let not_saved = |path: &Path, error: std::io::Error| {
            ModelUpdateError::NotSaved(format!("{}: {error}", path.display()))
        };
        // What the kept file held before, to put it back.
        let mut before = None;
        if let Some((kept, _, bytes)) = kept {
            let held = read(&kept).ok().flatten().map(|(_, bytes)| bytes);
            download::save(&kept, bytes).map_err(|error| not_saved(&kept, error))?;
            before = Some((kept, held));
        }
        if let Err(error) = download::save(&path, &bytes) {
            // A failed update leaves the directory as it was; what cannot be undone stays.
            if let Some((kept, held)) = before {
                let _ = match held {
                    Some(held) => download::save(&kept, &held),
                    None => std::fs::remove_file(&kept),
                };
            }
            return Err(not_saved(&path, error));
        }
        let saved = described(&found);
        let in_use = {
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            let files = model_files(&self.data).unwrap_or_default();
            self.read_again(&mut seen, files)
        };
        let today = in_use.model(today).unwrap_or_else(|| saved.clone());
        apply(in_use.models());
        Ok(ModelUpdated::Replaced { saved, today })
    }
}

impl Store {
    /// The date of a time of a request, with no running engine.
    fn date_for(&self, when: &When) -> Result<Date, MagneticError> {
        crate::local_time::resolver(&self.data)("time", when.clone())
            .map(date_of)
            .map_err(MagneticError::Time)
    }
}

impl Magnetic for Store {
    fn model(&self, when: &When) -> Result<Option<MagneticModel>, MagneticError> {
        Ok(self.in_use().model(self.date_for(when)?))
    }

    fn problem(&self) -> Option<String> {
        self.in_use().problem()
    }

    fn variation(&self, position: Position, when: &When) -> Result<Variation, MagneticError> {
        let date = self.date_for(when)?;
        self.in_use().variation(position, date)
    }

    fn course_at(
        &self,
        leg: &Leg,
        distance: Distance,
        when: &When,
    ) -> Result<LegCourse, MagneticError> {
        let date = self.date_for(when)?;
        self.in_use().course_at(leg, distance, date)
    }
}

impl MagneticUpdate for Store {
    fn update_magnetic_model(&self, kind: ModelKind) -> Result<ModelUpdated, ModelUpdateError> {
        self.update_by_hand(kind, date_of(crate::inputs::computer_clock()), |_| {})
    }
}

#[cfg(test)]
mod tests;
