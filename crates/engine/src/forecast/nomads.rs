//! Downloads of a model's run, on request: GFS from NOAA's GRIB filter (SPEC-0221, ADR-0038),
//! ECMWF's models through `ecmwf` (SPEC-0222), AROME through `meteofrance` (SPEC-0223) HRRR
//! from the same filter as GFS (SPEC-0224) and ICON-EU through `dwd` (SPEC-0225).

use std::time::Duration;

use engine_api::{
    Area, Download, Downloaded, ForecastError, ForecastModel, Product, ProductDownload, utc_text,
};
use ingest::grib::{self, Quantity};

use super::line::{Line, pause};
use super::{Forecasts, dwd, ecmwf, hrrr, meteofrance, noaa};
use crate::download;

#[cfg(test)]
mod tests;

/// Where the answers come from.
#[derive(Debug, Clone)]
pub(super) struct Source {
    /// The address of the filter's programs, without a slash at the end.
    pub address: String,
    /// The address of ECMWF's copy of its open data, without a slash at the end.
    pub ecmwf: String,
    /// The address of Météo-France's open data, without a slash at the end.
    pub meteofrance: String,
    /// The address of DWD's open data, without a slash at the end.
    pub dwd: String,
    /// The address of NOAA's bucket of S-111 files, without a slash at the end.
    pub currents: String,
    /// The models whose currents are asked for.
    pub current_models: &'static [noaa::Model],
    pub https_only: bool,
    /// Between one request and the next.
    pub pause: Duration,
    /// Milliseconds since 1970 UTC.
    pub now: fn() -> i64,
}

impl Default for Source {
    fn default() -> Self {
        Self {
            address: "https://nomads.ncep.noaa.gov/cgi-bin".to_owned(),
            ecmwf: "https://storage.googleapis.com/ecmwf-open-data".to_owned(),
            meteofrance: "https://meteofrance-pnt.s3.rbx.io.cloud.ovh.net".to_owned(),
            dwd: "https://opendata.dwd.de".to_owned(),
            currents: "https://noaa-s111-pds.s3.amazonaws.com".to_owned(),
            current_models: noaa::MODELS,
            https_only: true,
            pause: Duration::from_secs(1),
            now: crate::inputs::computer_clock,
        }
    }
}

/// The largest answer taken: a global field at 0.25° is about 1 MB.
const MOST_BYTES: u64 = 20 * 1024 * 1024;
/// The furthest GFS goes, and the furthest it goes hour by hour.
const MOST_HOURS: u32 = 384;
const MOST_HOURLY: u32 = 120;
/// Between one GFS run and the next.
const RUN_MS: i64 = 6 * 3_600_000;
/// Between one AROME run and the next, the furthest it goes and where it is.
const AROME_RUN_MS: i64 = 3 * 3_600_000;
const AROME_HOURS: u32 = 51;
/// Between one HRRR run and the next, the furthest any goes and the furthest those of 00, 06, 12
/// and 18 UTC go.
const HRRR_RUN_MS: i64 = 3_600_000;
const HRRR_HOURS: u32 = 48;
const HRRR_SHORT: u32 = 18;
const AROME_AREA: Area = Area {
    south: 37.5,
    north: 55.4,
    west: -12.0,
    east: 16.0,
};
/// The furthest ICON-EU goes, and the furthest every run of it goes.
const ICON_HOURS: u32 = 120;
const ICON_SHORT: u32 = 51;
/// How many runs are tried, the newest first.
const RUNS: usize = 4;
/// The furthest ECMWF goes, and the furthest its IFS runs of 06 and 18 UTC go.
const ECMWF_HOURS: u32 = 360;
const IFS_SHORT: u32 = 144;

pub(super) fn download(
    forecasts: &mut Forecasts,
    source: &Source,
    request: &Download,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<Downloaded, ForecastError> {
    check(request)?;
    let waves = request.waves && has_waves(request.model);
    let products: Vec<Product> = [(request.wind, Product::Wind), (waves, Product::Waves)]
        .into_iter()
        .filter_map(|(wanted, product)| wanted.then_some(product))
        .collect();
    let each = (request.hours / request.step) as usize + 1;
    let mut session = Session {
        source,
        line: Line::new(
            download::agent(source.https_only),
            source.pause,
            products.len() * each,
            progress,
        ),
        model: request.model,
        area: request.area,
        asked: false,
        packages: meteofrance::Packages::default(),
        positions: dwd::Positions::default(),
    };
    let mut report = Vec::new();
    for product in products {
        let mut got = ProductDownload {
            product,
            run: None,
            hours: Vec::new(),
            bytes: 0,
            failed: None,
        };
        if !session.line.stopped {
            session.product(forecasts, request, &mut got)?;
            // A model that failed is done with.
            let end = (report.len() + 1) * each;
            if got.failed.is_some() && session.line.done < end {
                session.line.told(end - session.line.done);
            }
        }
        report.push(got);
    }
    Ok(Downloaded {
        products: report,
        stopped: session.line.stopped,
    })
}

fn check(request: &Download) -> Result<(), ForecastError> {
    let Download {
        model,
        area,
        wind,
        waves,
        hours,
        step,
    } = *request;
    let why = if let Some(why) = area_problem(area) {
        why
    } else if !(wind || waves) {
        "neither wind nor waves are asked for"
    } else if !wind && !has_waves(model) {
        "AIFS, AROME, HRRR and ICON-EU have no waves"
    } else if model == ForecastModel::Arome && !reaches(area, AROME_AREA) {
        "the area is outside AROME's: 37.5 to 55.4 north, 12 west to 16 east"
    } else if model == ForecastModel::Hrrr && !reaches(area, hrrr::AREA) {
        "the area is outside HRRR's: 21.1 to 52.6 north, 134.1 to 60.9 west"
    } else if model == ForecastModel::IconEu && !reaches(area, dwd::AREA) {
        "the area is outside ICON-EU's: 29.5 to 70.5 north, 23.5 west to 62.5 east"
    } else if let Some(why) = times(model, hours, step) {
        why
    } else {
        return Ok(());
    };
    Err(ForecastError::BadRequest(why.to_owned()))
}

/// Why an area is not one.
pub(super) fn area_problem(area: Area) -> Option<&'static str> {
    let latitude = |degrees: f64| (-90.0..=90.0).contains(&degrees);
    let longitude = |degrees: f64| (-180.0..=180.0).contains(&degrees);
    let no_width = (area.east - area.west).rem_euclid(360.0) <= 0.0 && area.east <= area.west;
    if !(latitude(area.south) && latitude(area.north) && area.south < area.north) {
        Some("the south of the area is not below its north, both from -90 to 90")
    } else if !(longitude(area.west) && longitude(area.east)) {
        Some("the west and the east of the area are from -180 to 180")
    } else if no_width {
        Some("the area has no width")
    } else {
        None
    }
}

fn has_waves(model: ForecastModel) -> bool {
    matches!(model, ForecastModel::Gfs | ForecastModel::Ifs)
}

/// Whether an area has a part in common with a model's.
pub(super) fn reaches(area: Area, model: Area) -> bool {
    let mut width = (area.east - area.west).rem_euclid(360.0);
    if width <= 0.0 && area.east > area.west {
        width = 360.0;
    }
    area.south < model.north
        && area.north > model.south
        && ((model.west - area.west).rem_euclid(360.0) < width
            || (area.west - model.west).rem_euclid(360.0) < model.east - model.west)
}

/// Why a model does not have these hours at this step.
fn times(model: ForecastModel, hours: u32, step: u32) -> Option<&'static str> {
    let (steps, most, fine, fine_most): (&[u32], u32, u32, u32) = match model {
        ForecastModel::Gfs => (&[1, 3, 6, 12], MOST_HOURS, 1, MOST_HOURLY),
        ForecastModel::Ifs => (&[3, 6, 12], ECMWF_HOURS, 3, IFS_SHORT),
        ForecastModel::Aifs => (&[6, 12], ECMWF_HOURS, 6, ECMWF_HOURS),
        ForecastModel::Arome => (&[1, 3, 6], AROME_HOURS, 1, AROME_HOURS),
        ForecastModel::Hrrr => (&[1, 3, 6], HRRR_HOURS, 1, HRRR_HOURS),
        ForecastModel::IconEu => (&[1, 3, 6], ICON_HOURS, 1, ICON_HOURS),
    };
    if !steps.contains(&step) {
        Some(
            "the step is 1, 3, 6 or 12 hours for GFS, 3, 6 or 12 for IFS, 6 or 12 for AIFS, \
             1, 3 or 6 for AROME, HRRR and ICON-EU",
        )
    } else if hours > most || !hours.is_multiple_of(step) {
        Some(
            "the hours are a multiple of the step, at most 384 for GFS, 360 for ECMWF, 51 for \
             AROME, 48 for HRRR and \
             120 for ICON-EU",
        )
    } else if step == fine && hours > fine_most {
        Some("hour by hour goes 120 hours for GFS, and 3 hours at a time 144 for IFS")
    } else {
        None
    }
}

/// One download as it goes.
struct Session<'a> {
    source: &'a Source,
    line: Line<'a>,
    model: ForecastModel,
    area: Area,
    /// Whether anything has been asked, so that the next request waits.
    asked: bool,
    packages: meteofrance::Packages,
    positions: dwd::Positions,
}

impl Session<'_> {
    /// One model's run: the last hour first, which says that the run is there, then the others in
    /// order. The last is imported only after all of them, so that no gap is ever kept.
    fn product(
        &mut self,
        forecasts: &mut Forecasts,
        request: &Download,
        got: &mut ProductDownload,
    ) -> Result<(), ForecastError> {
        let last = request.hours;
        let cycle = match self.model {
            // Every three hours, as AROME.
            ForecastModel::Arome | ForecastModel::IconEu => AROME_RUN_MS,
            ForecastModel::Hrrr => HRRR_RUN_MS,
            _ => RUN_MS,
        };
        let newest = (self.source.now)().div_euclid(cycle) * cycle;
        // The run, and the answer for its last hour unless that hour is kept already.
        let mut found = None;
        let mut status = 0;
        // Where only some runs go so far: how far apart those are.
        let long = match self.model {
            ForecastModel::Ifs if last > IFS_SHORT => Some(2 * RUN_MS),
            ForecastModel::Hrrr if last > HRRR_SHORT => Some(RUN_MS),
            ForecastModel::IconEu if last > ICON_SHORT => Some(RUN_MS),
            _ => None,
        };
        let runs = (0..)
            .map(|back| newest - back * cycle)
            // The runs that go that far.
            .filter(|run| long.is_none_or(|apart| run.rem_euclid(apart) == 0));
        for (tried, run) in runs.take(RUNS).enumerate() {
            let asked = self.asked_for(got.product, run, last);
            if forecasts.store.has_answer(&asked)? {
                found = Some((run, None));
                break;
            }
            if tried > 0 {
                self.line.told(0);
                if self.line.stopped {
                    return Ok(());
                }
            }
            match self.answer(got.product, run, last) {
                Ok(answered) => {
                    found = Some((run, Some(answered)));
                    break;
                }
                Err(download::Failed::Stopped) => {
                    got.bytes += self.line.received;
                    return Ok(());
                }
                // What NOMADS answers for a file it does not have.
                Err(download::Failed::Status(code @ (403 | 404))) => status = code,
                Err(why) => {
                    got.failed = Some((last, why.to_string()));
                    return Ok(());
                }
            }
        }
        let Some((run, held)) = found else {
            let why = format!("no run of the last four has this hour (status {status})");
            got.failed = Some((last, why));
            return Ok(());
        };
        got.run = Some(run);
        if let Some((held, received)) = &held {
            got.bytes += received;
            if let Err(why) = verify(held, self.model, got.product, run, last) {
                got.failed = Some((last, why));
                return Ok(());
            }
        }
        self.line.told(1);
        for hour in (0..last).step_by(request.step as usize) {
            if self.line.stopped {
                return Ok(());
            }
            let asked = self.asked_for(got.product, run, hour);
            if forecasts.store.has_answer(&asked)? {
                got.hours.push(hour);
                self.line.told(1);
                continue;
            }
            let answer = match self.answer(got.product, run, hour) {
                Err(download::Failed::Stopped) => {
                    got.bytes += self.line.received;
                    return Ok(());
                }
                answer => answer,
            };
            let answer = answer
                .map_err(|why| why.to_string())
                .inspect(|(_, received)| got.bytes += received)
                .and_then(|(bytes, _)| {
                    verify(&bytes, self.model, got.product, run, hour).map(|()| bytes)
                });
            let why = match answer {
                Ok(bytes) => keep(forecasts, &bytes, self.cut(), &asked)?,
                Err(why) => Some(why),
            };
            if let Some(why) = why {
                got.failed = Some((hour, why));
                return Ok(());
            }
            got.hours.push(hour);
            self.line.told(1);
        }
        // All the hours before it are in, so it is kept even when the caller has just said stop.
        let failed = match held {
            Some((held, _)) => {
                let asked = self.asked_for(got.product, run, last);
                keep(forecasts, &held, self.cut(), &asked)?
            }
            None => None,
        };
        match failed {
            Some(why) => got.failed = Some((last, why)),
            None => got.hours.push(last),
        }
        Ok(())
    }

    /// What the store remembers an hour of a download by (SPEC-0265).
    fn asked_for(&self, product: Product, run: i64, hour: u32) -> String {
        let Area {
            south,
            north,
            west,
            east,
        } = self.area;
        let model = self.model;
        format!("{model:?} {product:?} {run} {hour} {south} {west} {north} {east}")
    }

    /// The answer for one forecast hour, and the bytes received for it.
    fn answer(
        &mut self,
        product: Product,
        run: i64,
        hour: u32,
    ) -> Result<(Vec<u8>, u64), download::Failed> {
        self.line.answer_begins();
        if self.model == ForecastModel::Arome {
            let address = &self.source.meteofrance;
            return self.packages.answer(&mut self.line, address, run, hour);
        }
        if self.model == ForecastModel::IconEu {
            let address = &self.source.dwd;
            return self.positions.answer(&mut self.line, address, run, hour);
        }
        if !matches!(self.model, ForecastModel::Gfs | ForecastModel::Hrrr) {
            let address = &self.source.ecmwf;
            return ecmwf::answer(&mut self.line, address, self.model, product, run, hour);
        }
        if self.asked {
            pause(self.source.pause);
        }
        self.asked = true;
        let query = match self.model {
            ForecastModel::Hrrr => hrrr::query(run, hour, self.area),
            _ => query(product, run, hour, self.area),
        };
        let address = format!("{}/{query}", self.source.address);
        let bytes = self.line.get(&address, MOST_BYTES)?;
        let received = bytes.len() as u64;
        Ok((bytes, received))
    }

    /// The area to cut an answer to: NOMADS has cut GFS to it, HRRR with a margin, and the others
    /// give whole fields.
    fn cut(&self) -> Option<Area> {
        (self.model != ForecastModel::Gfs).then_some(self.area)
    }
}

/// The program of the filter and what it is asked.
fn query(product: Product, run: i64, hour: u32, area: Area) -> String {
    let time = utc_text(run);
    let day: String = time.chars().take(10).filter(char::is_ascii_digit).collect();
    let cycle: String = time.chars().skip(11).take(2).collect();
    let west = area.west.rem_euclid(360.0);
    let mut width = (area.east - area.west).rem_euclid(360.0);
    if width <= 0.0 && area.east > area.west {
        width = 360.0;
    }
    let (program, directory, file, wanted) = match product {
        Product::Wind => (
            "filter_gfs_0p25.pl",
            "atmos",
            format!("gfs.t{cycle}z.pgrb2.0p25.f{hour:03}"),
            "var_UGRD=on&var_VGRD=on&var_GUST=on&var_PRMSL=on&var_TCDC=on&var_PRATE=on\
             &var_LCDC=on&var_MCDC=on&var_HCDC=on&var_VIS=on\
             &var_CRAIN=on&var_CFRZR=on&var_CICEP=on&var_CSNOW=on\
             &lev_10_m_above_ground=on&lev_surface=on&lev_mean_sea_level=on\
             &lev_entire_atmosphere=on&lev_low_cloud_layer=on\
             &lev_middle_cloud_layer=on&lev_high_cloud_layer=on",
        ),
        Product::Waves => (
            "filter_gfswave.pl",
            "wave%2Fgridded",
            format!("gfswave.t{cycle}z.global.0p25.f{hour:03}.grib2"),
            "var_HTSGW=on&var_DIRPW=on&var_PERPW=on&lev_surface=on",
        ),
    };
    format!(
        "{program}?dir=%2Fgfs.{day}%2F{cycle}%2F{directory}&file={file}&{wanted}\
         &subregion=&leftlon={west}&rightlon={}&toplat={}&bottomlat={}",
        west + width,
        area.north,
        area.south
    )
}

/// Whether an answer is what was asked for: every quantity, of this run and hour.
fn verify(
    bytes: &[u8],
    model: ForecastModel,
    product: Product,
    run: i64,
    hour: u32,
) -> Result<(), String> {
    let refused = |why: grib::Refusal| super::refused(why).to_string();
    let file = grib::read(bytes).map_err(refused)?;
    let wanted: Vec<Quantity> = match (model, product) {
        (ForecastModel::Gfs, Product::Wind) => vec![
            Quantity::WindEastward,
            Quantity::WindNorthward,
            Quantity::Gust,
            Quantity::Pressure,
            Quantity::CloudCover,
            Quantity::PrecipitationRate,
            Quantity::LowCloud,
            Quantity::MiddleCloud,
            Quantity::HighCloud,
            Quantity::Visibility,
            Quantity::RainFlag,
            Quantity::FreezingRainFlag,
            Quantity::IcePelletsFlag,
            Quantity::SnowFlag,
        ],
        (ForecastModel::Gfs, Product::Waves) => vec![
            Quantity::WaveHeight,
            Quantity::PrimaryWaveDirection,
            Quantity::PrimaryWavePeriod,
        ],
        (ForecastModel::Arome, _) => meteofrance::wanted(hour).to_vec(),
        (ForecastModel::Hrrr, _) => hrrr::WANTED.to_vec(),
        (ForecastModel::IconEu, _) => dwd::wanted(hour).map(|(_, quantity)| quantity).collect(),
        _ => ecmwf::wanted(model, product)
            .iter()
            .map(|(_, quantity)| *quantity)
            .collect(),
    };
    let run = run / 1_000;
    let valid = run + i64::from(hour) * 3_600;
    let mut there = Vec::new();
    for field in file.fields() {
        let field = field.map_err(refused)?;
        if field.identity.run != run || field.valid != valid {
            return Err("the answer is not the run and hour asked for".to_owned());
        }
        there.push(field.quantity);
    }
    if wanted.iter().all(|quantity| there.contains(quantity)) {
        Ok(())
    } else {
        Err("the answer lacks a quantity asked for".to_owned())
    }
}

/// Imports an answer; why it was not, if the file is at fault and not the store.
fn keep(
    forecasts: &mut Forecasts,
    bytes: &[u8],
    area: Option<Area>,
    asked: &str,
) -> Result<Option<String>, ForecastError> {
    match forecasts.import_area(bytes, area, Some(asked)) {
        Ok(_) => Ok(None),
        Err(why @ ForecastError::Refused(_)) => Ok(Some(why.to_string())),
        Err(error) => Err(error),
    }
}
