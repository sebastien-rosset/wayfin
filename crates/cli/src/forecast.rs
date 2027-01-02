//! The commands on the forecasts of a data directory (SPEC-0220).

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use engine_api::{
    Amount, Area, DatasetId, Download, ForecastChange, ForecastError, ForecastModel,
    ForecastQuality, ForecastRead, ForecastSample, Measure, ModelRun, Position, PrecipitationType,
    Product, ProductDownload, Sampled, Source, WaterProduct, When, utc_text,
};

use crate::say;

/// The largest file read: what the engine takes.
const MAX_BYTES: u64 = 1 << 30;

/// What is asked.
pub enum Request {
    List,
    Import(PathBuf),
    Delete(DatasetId),
    Download(Download),
    /// NOAA's current forecasts of an area.
    Currents(Area),
    /// The email that asks for a forecast, on a grid of this many degrees.
    Email(Download, f64),
    /// At a place, at a time or now.
    At(Position, Option<When>),
}

/// `forecast download SOUTH WEST NORTH EAST [--wind] [--waves] [--hours N] [--step H]
/// [--model gfs|ifs|aifs|arome|hrrr|icon-eu]`,
/// `forecast request SOUTH WEST NORTH EAST [--wind] [--waves] [--hours N] [--step H] [--spacing D]
/// [--model gfs|ifs]`,
/// `forecast import FILE`, `forecast delete ID` or `forecast at LAT LON [TIME]`.
pub fn request(arguments: &[OsString]) -> Option<Request> {
    let word = |at: usize| arguments.get(at).and_then(|a| a.to_str());
    if word(0)? == "download" {
        return wanted(arguments.get(1..)?, false).map(|(wanted, _)| Request::Download(wanted));
    }
    if word(0)? == "request" {
        return wanted(arguments.get(1..)?, true)
            .map(|(wanted, spacing)| Request::Email(wanted, spacing));
    }
    if word(0)? == "currents" {
        return area(arguments.get(1..)?).map(Request::Currents);
    }
    match (word(0)?, arguments.len()) {
        ("import", 2) => Some(Request::Import(arguments.get(1)?.into())),
        ("delete", 2) => word(1)?
            .parse()
            .ok()
            .map(|id| Request::Delete(DatasetId(id))),
        ("at", 3 | 4) => {
            let place =
                Position::from_degrees(word(1)?.parse().ok()?, word(2)?.parse().ok()?).ok()?;
            let time = match arguments.len() {
                4 => Some(word(3)?.parse().ok()?),
                _ => None,
            };
            Some(Request::At(place, time))
        }
        _ => None,
    }
}

/// `SOUTH WEST NORTH EAST`.
pub fn area(words: &[OsString]) -> Option<Area> {
    let degrees: Vec<f64> = words
        .iter()
        .map(|word| word.to_str()?.parse().ok())
        .collect::<Option<_>>()?;
    match degrees[..] {
        [south, west, north, east] => Some(Area {
            south,
            north,
            west,
            east,
        }),
        _ => None,
    }
}

/// A model as the commands name it.
pub fn model_word(model: ForecastModel) -> &'static str {
    match model {
        ForecastModel::Gfs => "gfs",
        ForecastModel::Ifs => "ifs",
        ForecastModel::Aifs => "aifs",
        ForecastModel::Arome => "arome",
        ForecastModel::Hrrr => "hrrr",
        ForecastModel::IconEu => "icon-eu",
    }
}

/// The model a command names.
pub fn model_named(word: &str) -> Option<ForecastModel> {
    [
        ForecastModel::Gfs,
        ForecastModel::Ifs,
        ForecastModel::Aifs,
        ForecastModel::Arome,
        ForecastModel::Hrrr,
        ForecastModel::IconEu,
    ]
    .into_iter()
    .find(|&model| model_word(model) == word)
}

/// What to download, with the defaults of SPEC-0221, or to ask for by email, with those of
/// SPEC-0253 and the grid spacing.
fn wanted(arguments: &[OsString], email: bool) -> Option<(Download, f64)> {
    let mut words = arguments.iter().map(|argument| argument.to_str());
    let mut degrees = || -> Option<f64> { words.next()??.parse().ok() };
    let (south, west, north, east) = (degrees()?, degrees()?, degrees()?, degrees()?);
    let (mut wind, mut waves, mut hours, mut step) = (false, false, None, None);
    let mut model = ForecastModel::Gfs;
    let mut spacing = 1.0;
    while let Some(word) = words.next() {
        match word? {
            "--wind" => wind = true,
            "--waves" => waves = true,
            "--hours" => hours = Some(words.next()??.parse().ok()?),
            "--step" => step = Some(words.next()??.parse().ok()?),
            "--spacing" if email => spacing = words.next()??.parse().ok()?,
            "--model" => {
                model = model_named(words.next()??)?;
            }
            _ => return None,
        }
    }
    if !(wind || waves) {
        (wind, waves) = (true, true);
    }
    // ECMWF's fields are global: fewer of them unless asked. AROME goes 51 hours, and every run of
    // HRRR 18.
    let (usual_hours, usual_step) = match model {
        _ if email => (72, 6),
        ForecastModel::Gfs => (120, 3),
        ForecastModel::Ifs | ForecastModel::Aifs => (120, 6),
        ForecastModel::Arome => (48, 3),
        ForecastModel::Hrrr => (18, 3),
        ForecastModel::IconEu => (48, 3),
    };
    let (hours, step) = (hours.unwrap_or(usual_hours), step.unwrap_or(usual_step));
    let download = Download {
        model,
        area: Area {
            south,
            north,
            west,
            east,
        },
        wind,
        waves,
        hours,
        step,
    };
    Some((download, spacing))
}

pub fn run(data: &Path, request: &Request) -> Result<(), String> {
    let mut forecasts = engine::forecasts(data).map_err(|error| error.to_string())?;
    let failed = |error: ForecastError| error.to_string();
    let mut out = io::stdout().lock();
    let written = match request {
        Request::List => forecasts
            .datasets()
            .map_err(failed)?
            .iter()
            .try_for_each(|dataset| {
                let measures: Vec<_> = dataset.measures.iter().map(|&m| name(m)).collect();
                writeln!(
                    out,
                    "{} {} {} to {} area {:.3} {:.3} {:.3} {:.3} deg {} bytes: {}",
                    dataset.id,
                    source(&dataset.source),
                    utc_text(dataset.first),
                    utc_text(dataset.last),
                    dataset.area.south,
                    dataset.area.west,
                    dataset.area.north,
                    dataset.area.east,
                    dataset.bytes,
                    measures.join(", ")
                )?;
                dataset
                    .source
                    .attribution()
                    .map_or(Ok(()), |text| writeln!(out, "  {text}"))
            }),
        Request::Import(path) => {
            let done = forecasts.import(&read(path)?).map_err(failed)?;
            writeln!(
                out,
                "{} added, {} replaced, {} unchanged, {} not read",
                done.added, done.replaced, done.unchanged, done.skipped
            )
        }
        Request::Email(wanted, spacing) => {
            let email = forecasts
                .email_request(wanted, *spacing)
                .map_err(|error| match error {
                    // Nothing was to be downloaded.
                    ForecastError::BadRequest(why) => format!("no request written: {why}"),
                    other => other.to_string(),
                })?;
            writeln!(
                out,
                "to: {}\n{}\nreply of about {} bytes",
                email.to, email.body, email.estimated_bytes
            )
        }
        Request::Download(request) => {
            // The caller is also told within an answer, with the count unchanged.
            let mut said = None;
            let done = forecasts
                .download(request, &mut |done, total| {
                    if said.replace(done) != Some(done) {
                        say(&format!("{done} of {total}"));
                    }
                    true
                })
                .map_err(failed)?;
            let written = done
                .products
                .iter()
                .try_for_each(|product| write_download(&mut out, product));
            // The centre whose licence asks for its name, and what was cut.
            let centre = match request.model {
                ForecastModel::Gfs | ForecastModel::Hrrr => None,
                ForecastModel::Ifs | ForecastModel::Aifs => {
                    Some((98, "cut to the area from the global fields"))
                }
                ForecastModel::Arome => Some((85, "cut to the area from the whole fields")),
                ForecastModel::IconEu => Some((78, "resampled and cut to the area")),
            };
            let written = written.and_then(|()| {
                let Some((centre, fields)) = centre else {
                    return Ok(());
                };
                let by = ModelRun {
                    centre,
                    process: 0,
                    run: 0,
                    member: None,
                };
                writeln!(out, "{}; {fields}", by.attribution().unwrap_or_default())
            });
            if done.products.iter().any(|product| product.failed.is_some()) {
                return Err("not all of the forecast was downloaded".to_owned());
            }
            written
        }
        Request::Currents(area) => {
            let mut said = None;
            let done = forecasts
                .download_currents(*area, &mut |done, total| {
                    if said.replace(done) != Some(done) {
                        say(&format!("{done} of {total}"));
                    }
                    true
                })
                .map_err(failed)?;
            let written = done.models.iter().try_for_each(|model| {
                let run = model.run.map_or_else(
                    || "no run".to_owned(),
                    |run| format!("run {}", utc_text(run)),
                );
                writeln!(
                    out,
                    "{}: {run}, {} files kept, {} held before, {} bytes",
                    model.model, model.files, model.held, model.bytes
                )?;
                model.failed.as_ref().map_or(Ok(()), |why| {
                    writeln!(out, "{}: failed: {why}", model.model)
                })
            });
            if done.models.iter().any(|model| model.failed.is_some()) {
                return Err("not all of the currents were downloaded".to_owned());
            }
            written
        }
        Request::Delete(id) => {
            forecasts.delete(*id).map_err(failed)?;
            Ok(())
        }
        Request::At(place, time) => {
            let time = match time {
                Some(time) => time.clone(),
                None => When::Utc(now()?),
            };
            forecasts
                .sample(&[(*place, time)])
                .map_err(failed)?
                .iter()
                .flatten()
                .try_for_each(|sample| write_sample(&mut out, sample))
        }
    };
    written.map_err(|error| format!("cannot write: {error}"))
}

fn write_download(out: &mut impl Write, product: &ProductDownload) -> io::Result<()> {
    let name = match product.product {
        Product::Wind => "wind",
        Product::Waves => "waves",
    };
    let run = product.run.map_or_else(
        || "no run".to_owned(),
        |run| format!("run {}", utc_text(run)),
    );
    let hours = product
        .hours
        .last()
        .map_or_else(|| "nothing".to_owned(), |last| format!("to hour {last}"));
    writeln!(out, "{name}: {run}, kept {hours}, {} bytes", product.bytes)?;
    product.failed.as_ref().map_or(Ok(()), |(hour, why)| {
        writeln!(out, "{name}: hour {hour} failed: {why}")
    })
}

/// The computer's time.
// The tool is a head: it reads the clock to ask about now.
#[allow(clippy::disallowed_methods)]
pub fn now() -> Result<i64, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .ok_or_else(|| "the computer's clock is not set".to_owned())
}

pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    let failed = |error: io::Error| format!("{}: {error}", path.display());
    let mut bytes = Vec::new();
    // One byte over, so that the engine refuses a file that is too large.
    File::open(path)
        .map_err(failed)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    Ok(bytes)
}

fn source(source: &Source) -> String {
    let water = match source {
        Source::Model(of) => return model(*of),
        Source::Water(water) => water,
    };
    let product = match water.product {
        WaterProduct::Current { depth, kind } => format!("current at {depth:.1} m ({kind:?})"),
        WaterProduct::Level { datum, epsg } => {
            let list = if epsg { "EPSG" } else { "S-100" };
            format!("water level above {list} datum {datum}")
        }
    };
    format!(
        "{product} of {} issued {}",
        water.area,
        utc_text(water.issued)
    )
}

fn model(model: ModelRun) -> String {
    let member = model
        .member
        .map_or_else(String::new, |member| format!(" member {member}"));
    format!(
        "centre {} model {}{member} run {}",
        model.centre,
        model.process,
        utc_text(model.run)
    )
}

fn name(measure: Measure) -> &'static str {
    match measure {
        Measure::Wind => "wind",
        Measure::Gust => "gust",
        Measure::Pressure => "pressure",
        Measure::CloudCover => "cloud cover",
        Measure::LowCloud => "low cloud",
        Measure::MiddleCloud => "middle cloud",
        Measure::HighCloud => "high cloud",
        Measure::PrecipitationType => "precipitation type",
        Measure::Visibility => "visibility",
        Measure::Precipitation => "precipitation",
        Measure::WaveHeight => "wave height",
        Measure::PrimaryWaveDirection => "primary wave direction",
        Measure::MeanWaveDirection => "mean wave direction",
        Measure::PrimaryWavePeriod => "primary wave period",
        Measure::MeanWavePeriod => "mean wave period",
        Measure::PeakWavePeriod => "peak wave period",
        Measure::Current => "current",
        Measure::WaterLevel => "water level",
    }
}

fn write_sample(out: &mut impl Write, sample: &ForecastSample) -> io::Result<()> {
    // Whole hours are enough for the age of a run.
    writeln!(
        out,
        "{} {} age {} h",
        sample.dataset,
        source(&sample.source),
        sample.age / 3_600_000
    )?;
    sample
        .values
        .iter()
        .try_for_each(|value| writeln!(out, "  {} {}", name(value.measure), shown(value)))
}

fn shown(value: &Sampled) -> String {
    let quality = match value.quality {
        ForecastQuality::Exact => "exact",
        ForecastQuality::Interpolated => "interpolated",
        ForecastQuality::BeyondHorizon => "beyond horizon",
        ForecastQuality::Missing => "missing",
    };
    let unit = value.measure.unit();
    match value.amount {
        None => format!("- ({quality})"),
        Some(Amount::Number(number)) => match value.measure {
            Measure::CloudCover | Measure::LowCloud | Measure::MiddleCloud | Measure::HighCloud => {
                format!("{:.0} % ({quality})", number * 100.0)
            }
            Measure::Visibility => format!("{:.1} km ({quality})", number / 1_000.0),
            // 1 kg/m² of water is 1 mm deep.
            Measure::Precipitation => format!("{:.1} mm/h ({quality})", number * 3_600.0),
            _ => format!("{number:.1} {unit} ({quality})"),
        },
        Some(Amount::Precipitation(kind)) => {
            let kind = match kind {
                PrecipitationType::None => "none",
                PrecipitationType::Rain => "rain",
                PrecipitationType::FreezingRain => "freezing rain",
                PrecipitationType::Snow => "snow",
                PrecipitationType::Mixed => "mixed",
                PrecipitationType::IcePellets => "ice pellets",
            };
            format!("{kind} ({quality})")
        }
        Some(Amount::From(from)) => {
            format!("from {:.0} deg ({quality})", from.to_degrees())
        }
        Some(Amount::Current { speed, towards }) => format!(
            "{speed:.2} {unit} towards {:.0} deg ({quality})",
            towards.to_degrees()
        ),
        Some(Amount::Wind { speed, from }) => format!(
            "{speed:.1} {unit} from {:.0} deg ({quality})",
            from.to_degrees()
        ),
    }
}

#[cfg(test)]
mod tests;
