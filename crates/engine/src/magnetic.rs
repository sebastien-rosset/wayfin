//! The magnetic model in force (SPEC-0148), and fetching a newer one (SPEC-0174).

use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use engine_api::{
    Magnetic, MagneticError, MagneticModel, MagneticUpdate, ModelKind, ModelUpdateError,
    ModelUpdated,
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

/// The model to use: of `built_in` and the files of the data directory, the one with the latest
/// epoch, among those the highest degree, and a file before `built_in`. With what is wrong with a
/// file that cannot be read or is older than `built_in`.
pub fn load(directory: &Path, built_in: Option<Model>) -> (Option<Model>, Option<String>) {
    let mut problems = Vec::new();
    let mut best: Option<Model> = None;
    for name in [FILE, HIGH_FILE] {
        match read(&directory.join(name)) {
            Ok(None) => {}
            Ok(Some(found)) => {
                if built_in
                    .as_ref()
                    .is_some_and(|own| found.epoch() < own.epoch())
                {
                    problems.push(format!("{name}: older than the built-in model"));
                } else if best.as_ref().is_none_or(|best| finer(&found, best)) {
                    best = Some(found);
                }
            }
            Err(why) => problems.push(format!("{name}: {why}")),
        }
    }
    let model = match (best, built_in) {
        (Some(file), Some(own)) if finer(&own, &file) => Some(own),
        (file, own) => file.or(own),
    };
    let problem = (!problems.is_empty()).then(|| problems.join("; "));
    (model, problem)
}

/// Whether a model is to be taken before another: of a later epoch, or of the same and a higher
/// degree.
fn finer(model: &Model, than: &Model) -> bool {
    model.epoch() > than.epoch()
        || (model.epoch() == than.epoch() && model.degree() > than.degree())
}

/// The model of a file, `None` when there is no file.
fn read(path: &Path) -> Result<Option<Model>, String> {
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(MOST_BYTES + 1).read_to_end(&mut bytes));
    match read {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
        Ok(_) if bytes.len() as u64 > MOST_BYTES => Err("too long for a model".to_owned()),
        Ok(_) => Model::read(&bytes)
            .map(Some)
            .map_err(|error| error.to_string()),
    }
}

/// The models in force: the built-in ones, and `current`, which [`load`] chose.
pub fn models(current: Option<Model>) -> Models {
    let built_in = Models::built_in().unwrap_or_default();
    match current {
        Some(model) => built_in.with(model),
        None => built_in,
    }
}

/// The model in force as clients ask it.
#[derive(Debug)]
pub struct InForce {
    models: Models,
    problem: Option<String>,
}

impl InForce {
    /// What [`load`] found.
    pub fn new((model, problem): (Option<Model>, Option<String>)) -> Self {
        Self {
            models: models(model),
            problem,
        }
    }
}

impl Magnetic for InForce {
    fn model(&self, date: Date) -> Option<MagneticModel> {
        self.models.on(date).map(described)
    }

    fn problem(&self) -> Option<String> {
        self.problem.clone()
    }

    fn variation(&self, position: Position, date: Date) -> Result<Variation, MagneticError> {
        self.models
            .on(date)
            .ok_or(MagneticError::NoModel)?
            .variation(position, Distance::ZERO, date)
            .map_err(MagneticError::NoVariation)
    }

    fn course_at(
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

/// The models of a data directory, which an update replaces while they are asked.
#[derive(Debug, Clone)]
pub struct Store {
    in_use: Arc<Mutex<Arc<InForce>>>,
    data: PathBuf,
    /// Where an update fetches from, and whether only HTTPS is followed.
    from: (String, bool),
    /// Held while an update runs, so that two do not write or apply at once.
    updating: Arc<Mutex<()>>,
}

impl Store {
    /// The models of a data directory, and what is wrong with a file there that is not used.
    pub fn load(data: &Path) -> (Self, Option<String>) {
        let found = load(data, Model::built_in().ok());
        let problem = found.1.clone();
        let store = Self {
            in_use: Arc::new(Mutex::new(Arc::new(InForce::new(found)))),
            data: data.to_owned(),
            from: (PUBLISHED.to_owned(), true),
            updating: Arc::default(),
        };
        (store, problem)
    }

    /// Fetches from another address, as the tests do.
    #[cfg(test)]
    pub(crate) fn fetching_from(mut self, address: String, https_only: bool) -> Self {
        self.from = (address, https_only);
        self
    }

    fn in_use(&self) -> Arc<InForce> {
        Arc::clone(&self.in_use.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The models in force now.
    pub fn models(&self) -> Models {
        self.in_use().models.clone()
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
        let (name, high) = match kind {
            ModelKind::Standard => (FILE, false),
            ModelKind::High => (HIGH_FILE, true),
        };
        let address = format!("{}/{name}", self.from.0);
        let bytes =
            download::fetch(&address, self.from.1, MOST_BYTES).map_err(ModelUpdateError::Fetch)?;
        let found =
            Model::read(&bytes).map_err(|error| ModelUpdateError::Refused(error.to_string()))?;
        if (found.degree() > STANDARD_DEGREE) != high {
            return Err(ModelUpdateError::Refused(format!(
                "a model of degree {}",
                found.degree()
            )));
        }
        let path = self.data.join(name);
        // A file that cannot be read is no model to compare with: it is replaced.
        let there = read(&path);
        let built_in = Model::built_in().ok();
        let replaced = [
            there.as_ref().ok().and_then(Option::as_ref),
            built_in.as_ref(),
        ];
        if replaced
            .into_iter()
            .flatten()
            .any(|held| found.older_than(held))
        {
            return Err(ModelUpdateError::Older);
        }
        let same = match &there {
            Ok(Some(held)) => *held == found,
            Ok(None) => built_in.as_ref() == Some(&found),
            Err(_) => false,
        };
        if same {
            return Ok(ModelUpdated::UpToDate);
        }
        download::save(&path, &bytes)
            .map_err(|error| ModelUpdateError::NotSaved(format!("{}: {error}", path.display())))?;
        let (current, problem) = load(&self.data, built_in);
        let saved = described(&found);
        let in_use = InForce::new((current, problem));
        let today = in_use.model(today).unwrap_or_else(|| saved.clone());
        let models = in_use.models.clone();
        *self.in_use.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(in_use);
        apply(models);
        Ok(ModelUpdated::Replaced { saved, today })
    }
}

impl Magnetic for Store {
    fn model(&self, date: Date) -> Option<MagneticModel> {
        self.in_use().model(date)
    }

    fn problem(&self) -> Option<String> {
        self.in_use().problem()
    }

    fn variation(&self, position: Position, date: Date) -> Result<Variation, MagneticError> {
        self.in_use().variation(position, date)
    }

    fn course_at(
        &self,
        leg: &Leg,
        distance: Distance,
        date: Date,
    ) -> Result<LegCourse, MagneticError> {
        self.in_use().course_at(leg, distance, date)
    }
}

impl MagneticUpdate for Store {
    fn update_magnetic_model(&self, kind: ModelKind) -> Result<ModelUpdated, ModelUpdateError> {
        self.update_and(kind, date_of(crate::inputs::computer_clock()), |_| {})
    }
}

#[cfg(test)]
mod tests;
