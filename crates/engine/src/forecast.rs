//! The forecasts of a data directory: GRIB2 files (SPEC-0220) and S-104 and S-111 files
//! (SPEC-0261) into the store.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use database::forecast::{Field, Forecasts as Store};
use engine_api::JobRequest;
use engine_api::{
    Area, CurrentsDownloaded, DatasetId, DatasetSummary, Download, Downloaded, EmailRequest,
    ForecastChange, ForecastError, ForecastRead, ForecastSample, Imported, Measure, ModelRun,
    Position, Source, When,
};
use envstore::grid::Grid;
use envstore::sample::Component;
use ingest::grib::{self, Quantity, Statistic};
use s100_grid::{Dataset, Limits};

mod dwd;
pub(crate) mod ecmwf;
mod hrrr;
pub(crate) mod line;
mod meteofrance;
pub(crate) mod noaa;
mod nomads;
mod saildocs;
#[cfg(test)]
pub(crate) mod testing;

#[derive(Debug)]
pub(crate) struct Forecasts {
    store: Store,
    source: nomads::Source,
    /// The data directory, whose jobs a download is kept in.
    data: PathBuf,
}

impl Forecasts {
    #[cfg(test)]
    pub(crate) fn fetching_currents_from(&mut self, address: String) {
        self.source.currents = address;
        self.source.https_only = false;
        self.source.pause = std::time::Duration::ZERO;
    }

    pub(crate) fn open(data: &Path) -> Result<Self, ForecastError> {
        Store::open(data).map(|store| Self {
            store,
            source: nomads::Source::default(),
            data: data.to_owned(),
        })
    }
}

impl ForecastRead for Forecasts {
    fn datasets(&self) -> Result<Vec<DatasetSummary>, ForecastError> {
        self.store.datasets()
    }

    fn sample(&self, at: &[(Position, When)]) -> Result<Vec<Vec<ForecastSample>>, ForecastError> {
        let resolve = crate::local_time::resolver(&self.data);
        let at = at
            .iter()
            .enumerate()
            .map(|(n, (position, when))| {
                Ok((
                    *position,
                    resolve(&format!("time {}", n + 1), when.clone())?,
                ))
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(ForecastError::Time)?;
        self.store.sample(&at, crate::inputs::computer_clock())
    }

    fn email_request(
        &self,
        wanted: &Download,
        spacing: f64,
    ) -> Result<EmailRequest, ForecastError> {
        email_request(wanted, spacing)
    }
}

/// The email that asks Saildocs for a forecast (SPEC-0253).
pub(crate) fn email_request(
    wanted: &Download,
    spacing: f64,
) -> Result<EmailRequest, ForecastError> {
    saildocs::request(wanted, spacing)
}

impl Forecasts {
    /// The download itself, which [`ForecastChange::download_currents`] keeps as a job.
    pub(crate) fn fetch_currents(
        &mut self,
        area: Area,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<CurrentsDownloaded, ForecastError> {
        let done = noaa::download(self, &self.source.clone(), area, progress)?;
        self.remove_outdated((self.source.now)())?;
        Ok(done)
    }

    /// The download itself, which [`ForecastChange::download`] keeps as a job.
    pub(crate) fn fetch(
        &mut self,
        request: &Download,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<Downloaded, ForecastError> {
        let done = nomads::download(self, &self.source.clone(), request, progress)?;
        self.remove_outdated((self.source.now)())?;
        Ok(done)
    }
}

impl ForecastChange for Forecasts {
    fn import(&mut self, file: &[u8]) -> Result<Imported, ForecastError> {
        // Told apart by the first bytes; anything else is taken for GRIB, whose reader says no.
        if s100_grid::is_hdf5(file) {
            contained(|| self.import_water(file, None, None))
        } else {
            self.import_area(file, None, None)
        }
    }

    fn download(
        &mut self,
        request: &Download,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<Downloaded, ForecastError> {
        let data = self.data.clone();
        crate::jobs::tracked(
            &data,
            &JobRequest::Forecast(*request),
            |watch| {
                self.fetch(request, &mut |done, total| {
                    let wanted = watch(done, total);
                    progress(done, total) && wanted
                })
            },
            crate::jobs::forecast_ended,
        )
    }

    fn download_currents(
        &mut self,
        area: Area,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<CurrentsDownloaded, ForecastError> {
        let data = self.data.clone();
        crate::jobs::tracked(
            &data,
            &JobRequest::Currents { area },
            |watch| {
                self.fetch_currents(area, &mut |done, total| {
                    let wanted = watch(done, total);
                    progress(done, total) && wanted
                })
            },
            crate::jobs::currents_ended,
        )
    }

    fn delete(&mut self, id: DatasetId) -> Result<(), ForecastError> {
        self.store.delete(id)
    }
}

impl Forecasts {
    /// Removes the datasets that newer ones have made useless (SPEC-0340), after a download.
    pub(crate) fn remove_outdated(&mut self, now: i64) -> Result<(), ForecastError> {
        for id in envstore::retention::outdated(&self.datasets()?, now) {
            self.store.delete(id)?;
        }
        Ok(())
    }

    /// Whether what a download `asked` for is kept. A store that cannot say is asked again.
    fn holds(&self, asked: &str) -> bool {
        self.store.has_answer(asked).unwrap_or(false)
    }

    /// Imports a downloaded current file, or the part of it around an area.
    fn keep_currents(
        &mut self,
        file: &[u8],
        area: Option<Area>,
        asked: &str,
    ) -> Result<(), ForecastError> {
        contained(|| self.import_water(file, area, Some(asked))).map(|_| ())
    }

    /// Imports an S-104 or S-111 file, or of it only the part around an area, all of it or none,
    /// remembering what download it answers.
    fn import_water(
        &mut self,
        file: &[u8],
        area: Option<Area>,
        asked: Option<&str>,
    ) -> Result<Imported, ForecastError> {
        // Before it is copied for the reader.
        if file.len() > Limits::default().file_bytes {
            return Err(refused_water(s100_grid::Refusal::TooLarge));
        }
        let data = Dataset::open(file.to_vec()).map_err(refused_water)?;
        // One time step is decoded at a time, inside the one change.
        // A file of a whole model may not reach the area: then there is nothing of it to keep.
        if area.is_some_and(|area| !noaa::reaches_grid(area, data.grid())) {
            return Ok(Imported::default());
        }
        let fields = data.fields().map(|field| {
            let field = field.map_err(refused_water)?;
            match area {
                Some(area) => cut(field, area),
                None => Ok(field),
            }
        });
        self.store.add_answer(asked, fields)
    }

    /// Imports a file, or of each of its fields only the part around an area, remembering what
    /// download it answers.
    pub(crate) fn import_area(
        &mut self,
        grib: &[u8],
        area: Option<Area>,
        asked: Option<&str>,
    ) -> Result<Imported, ForecastError> {
        let file = grib::read(grib).map_err(refused)?;
        let skipped: usize = file.skipped().iter().map(|(_, count)| count).sum();
        let mut fields = file.fields().peekable();
        if fields.peek().is_none() {
            return Err(ForecastError::Refused(
                "it has nothing that is read".to_owned(),
            ));
        }
        // Decoded one at a time, inside the one change.
        // A maximum over no time is no maximum: ECMWF writes a gust of 0 for hour 0. Nor is a
        // total over no time one.
        let mut empty = 0;
        let fields = fields.filter(|field| {
            let none = matches!(field, Ok(field) if field.interval_start == Some(field.valid)
                && matches!(field.statistic, Some(Statistic::Maximum | Statistic::Accumulation)));
            empty += usize::from(none);
            !none
        });
        let fields = fields.map(|field| {
            let field = field.map(stored).map_err(refused)?;
            match area {
                Some(area) => cut(field, area),
                None => Ok(field),
            }
        });
        let done = self.store.add_answer(asked, fields)?;
        Ok(Imported {
            skipped: skipped + empty,
            ..done
        })
    }
}

/// The part of a field around an area.
fn cut(field: Field, area: Area) -> Result<Field, ForecastError> {
    let (grid, values) = field
        .grid
        .crop(
            &field.values,
            (area.south, area.north),
            (area.west, area.east),
        )
        .ok_or_else(|| ForecastError::Refused("it does not reach the area".to_owned()))?;
    Ok(Field {
        grid,
        values,
        ..field
    })
}

fn refused(why: grib::Refusal) -> ForecastError {
    use grib::Refusal;
    ForecastError::Refused(
        match why {
            Refusal::NotGrib => "it is not a GRIB file",
            Refusal::Truncated => "it ends early",
            Refusal::BadLength => "a length in it is wrong",
            Refusal::BadPointCount => "a field has a wrong number of points",
            Refusal::TooLarge => "it is too large",
            Refusal::Malformed => "a field in it cannot be read",
        }
        .to_owned(),
    )
}

/// A panic of the HDF5 reader, which is young and reads untrusted files, refuses the file: the
/// store's change is given up as it unwinds, and the program goes on.
fn contained<T>(read: impl FnOnce() -> Result<T, ForecastError>) -> Result<T, ForecastError> {
    catch_unwind(AssertUnwindSafe(read))
        .unwrap_or_else(|_| Err(ForecastError::Refused("the reader failed on it".to_owned())))
}

fn refused_water(why: s100_grid::Refusal) -> ForecastError {
    use s100_grid::Refusal;
    ForecastError::Refused(
        match why {
            Refusal::NotHdf5 => "it is not an HDF5 file",
            Refusal::Malformed => "something in it is missing or cannot be read",
            Refusal::Product => "it is an HDF5 file but neither S-104 nor S-111",
            Refusal::Edition => "it is of an edition of its product that is not read",
            Refusal::Coding => "its points are not a regular grid in the order that is read",
            Refusal::Coordinates => "its coordinates or vertical datum are not ones that are read",
            Refusal::Instances => "it has more than one feature instance",
            Refusal::Shape => "a time step does not fit the grid, or their number is wrong",
            Refusal::Times => "its times cannot be read or do not increase",
            Refusal::Value => "a value in it is outside what is allowed",
            Refusal::Unwritten => "points of a time step were never written",
            Refusal::TooLarge => "it is too large",
        }
        .to_owned(),
    )
}

/// The model a generating process stands for. NCEP numbers the hour 0 of GFS as an analysis (81)
/// and its other hours as the forecast model (96): they are one run.
fn model_of(centre: u16, process: u8) -> u8 {
    match (centre, process) {
        (7, 81) => 96,
        _ => process,
    }
}

/// A decoded field as the store keeps it, with times in milliseconds.
fn stored(field: grib::Field) -> Field {
    let millis = |seconds: i64| seconds.saturating_mul(1_000);
    let component = match field.quantity {
        Quantity::WindEastward => Component::WindEastward,
        Quantity::WindNorthward => Component::WindNorthward,
        Quantity::Gust => Component::Scalar(Measure::Gust),
        Quantity::Pressure => Component::Scalar(Measure::Pressure),
        Quantity::CloudCover => Component::Scalar(Measure::CloudCover),
        Quantity::PrecipitationRate => Component::Scalar(Measure::Precipitation),
        Quantity::Precipitation => Component::PrecipitationTotal,
        Quantity::LowCloud => Component::Scalar(Measure::LowCloud),
        Quantity::MiddleCloud => Component::Scalar(Measure::MiddleCloud),
        Quantity::HighCloud => Component::Scalar(Measure::HighCloud),
        Quantity::Visibility => Component::Scalar(Measure::Visibility),
        Quantity::PrecipitationType => Component::Scalar(Measure::PrecipitationType),
        Quantity::RainFlag => Component::RainFlag,
        Quantity::FreezingRainFlag => Component::FreezingRainFlag,
        Quantity::IcePelletsFlag => Component::IcePelletsFlag,
        Quantity::SnowFlag => Component::SnowFlag,
        Quantity::WaveHeight => Component::Scalar(Measure::WaveHeight),
        Quantity::PrimaryWaveDirection => Component::Scalar(Measure::PrimaryWaveDirection),
        Quantity::MeanWaveDirection => Component::Scalar(Measure::MeanWaveDirection),
        Quantity::PrimaryWavePeriod => Component::Scalar(Measure::PrimaryWavePeriod),
        Quantity::MeanWavePeriod => Component::Scalar(Measure::MeanWavePeriod),
        Quantity::PeakWavePeriod => Component::Scalar(Measure::PeakWavePeriod),
    };
    let grid = field.grid;
    Field {
        source: Source::Model(ModelRun {
            centre: field.identity.centre,
            process: model_of(field.identity.centre, field.identity.process),
            run: millis(field.identity.run),
            member: field.identity.member,
        }),
        component,
        valid: millis(field.valid),
        interval_start: field.interval_start.map(millis),
        grid: Grid {
            south: grid.south.degrees(),
            west: grid.west.degrees(),
            latitude_step: grid.latitude_step.degrees(),
            longitude_step: grid.longitude_step.degrees(),
            rows: grid.rows,
            columns: grid.columns,
        },
        values: field.values,
    }
}

#[cfg(test)]
mod tests;
