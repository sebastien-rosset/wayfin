//! The forecasts of a data directory (SPEC-0220): GRIB2 files into the store.

use std::path::{Path, PathBuf};

use database::forecast::{Field, Forecasts as Store};
use engine_api::JobRequest;
use engine_api::{
    Area, DatasetId, DatasetSummary, Download, Downloaded, EmailRequest, ForecastChange,
    ForecastError, ForecastRead, ForecastSample, Imported, Measure, ModelRun, Position, Source,
};
use envstore::grid::Grid;
use envstore::sample::Component;
use ingest::grib::{self, Quantity, Statistic};

mod dwd;
pub(crate) mod ecmwf;
mod hrrr;
pub(crate) mod line;
mod meteofrance;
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

    fn sample(&self, at: &[(Position, i64)]) -> Result<Vec<Vec<ForecastSample>>, ForecastError> {
        self.store.sample(at, crate::inputs::computer_clock())
    }

    fn email_request(
        &self,
        wanted: &Download,
        spacing: f64,
    ) -> Result<EmailRequest, ForecastError> {
        saildocs::request(wanted, spacing)
    }
}

impl Forecasts {
    /// The download itself, which [`ForecastChange::download`] keeps as a job.
    pub(crate) fn fetch(
        &mut self,
        request: &Download,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<Downloaded, ForecastError> {
        nomads::download(self, &self.source.clone(), request, progress)
    }
}

impl ForecastChange for Forecasts {
    fn import(&mut self, grib: &[u8]) -> Result<Imported, ForecastError> {
        self.import_area(grib, None, None)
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

    fn delete(&mut self, id: DatasetId) -> Result<(), ForecastError> {
        self.store.delete(id)
    }
}

impl Forecasts {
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
        // A maximum over no time is no maximum: ECMWF writes a gust of 0 for hour 0.
        let mut empty = 0;
        let fields = fields.filter(|field| {
            let none = matches!(field, Ok(field) if field.interval_start == Some(field.valid)
                && field.statistic == Some(Statistic::Maximum));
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
            Refusal::Edition1 => "it is a GRIB edition 1 file, and edition 2 is read",
            Refusal::Truncated => "it ends early",
            Refusal::BadLength => "a length in it is wrong",
            Refusal::BadPointCount => "a field has a wrong number of points",
            Refusal::TooLarge => "it is too large",
            Refusal::Malformed => "a field in it cannot be read",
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
