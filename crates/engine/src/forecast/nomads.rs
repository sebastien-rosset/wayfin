//! GFS and GFS-Wave from NOAA's GRIB filter, on request (SPEC-0221, ADR-0038).

use std::time::Duration;

use engine_api::{
    Area, Download, Downloaded, ForecastChange, ForecastError, Product, ProductDownload, utc_text,
};
use ingest::grib::{self, Quantity};

use super::Forecasts;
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
/// How many runs are tried, the newest first.
const RUNS: i64 = 4;

pub(super) fn download(
    forecasts: &mut Forecasts,
    source: &Source,
    request: &Download,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<Downloaded, ForecastError> {
    check(request)?;
    let products: Vec<Product> = [
        (request.wind, Product::Wind),
        (request.waves, Product::Waves),
    ]
    .into_iter()
    .filter_map(|(wanted, product)| wanted.then_some(product))
    .collect();
    let each = (request.hours / request.step) as usize + 1;
    let mut session = Session {
        source,
        agent: download::agent(source.https_only),
        area: request.area,
        asked: false,
        done: 0,
        total: products.len() * each,
        progress,
        stopped: false,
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
        if !session.stopped {
            session.product(forecasts, request, &mut got)?;
            // A model that failed is done with.
            let end = (report.len() + 1) * each;
            if got.failed.is_some() && session.done < end {
                session.told(end - session.done);
            }
        }
        report.push(got);
    }
    Ok(Downloaded {
        products: report,
        stopped: session.stopped,
    })
}

fn check(request: &Download) -> Result<(), ForecastError> {
    let Download {
        model: _,
        area,
        wind,
        waves,
        hours,
        step,
    } = *request;
    let latitude = |degrees: f64| (-90.0..=90.0).contains(&degrees);
    let longitude = |degrees: f64| (-180.0..=180.0).contains(&degrees);
    let no_width = (area.east - area.west).rem_euclid(360.0) <= 0.0 && area.east <= area.west;
    let why = if !(latitude(area.south) && latitude(area.north) && area.south < area.north) {
        "the south of the area is not below its north, both from -90 to 90"
    } else if !(longitude(area.west) && longitude(area.east)) {
        "the west and the east of the area are from -180 to 180"
    } else if no_width {
        "the area has no width"
    } else if !(wind || waves) {
        "neither wind nor waves are asked for"
    } else if !matches!(step, 1 | 3 | 6 | 12) {
        "the step is 1, 3, 6 or 12 hours"
    } else if hours > MOST_HOURS || hours % step != 0 {
        "the hours are at most 384 and a multiple of the step"
    } else if step == 1 && hours > MOST_HOURLY {
        "hour by hour goes 120 hours"
    } else {
        return Ok(());
    };
    Err(ForecastError::BadRequest(why.to_owned()))
}

/// One download as it goes.
struct Session<'a> {
    source: &'a Source,
    agent: ureq::Agent,
    area: Area,
    /// Whether anything has been asked, so that the next request waits.
    asked: bool,
    done: usize,
    total: usize,
    progress: &'a mut dyn FnMut(usize, usize) -> bool,
    stopped: bool,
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
        let newest = (self.source.now)().div_euclid(RUN_MS) * RUN_MS;
        let mut found = None;
        let mut status = 0;
        for back in 0..RUNS {
            if back > 0 {
                self.told(0);
                if self.stopped {
                    return Ok(());
                }
            }
            let run = newest - back * RUN_MS;
            match self.answer(got.product, run, last) {
                Ok(bytes) => {
                    found = Some((run, bytes));
                    break;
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
        got.bytes += held.len() as u64;
        if let Err(why) = verify(&held, got.product, run, last) {
            got.failed = Some((last, why));
            return Ok(());
        }
        self.told(1);
        for hour in (0..last).step_by(request.step as usize) {
            if self.stopped {
                return Ok(());
            }
            let answer = self
                .answer(got.product, run, hour)
                .map_err(|why| why.to_string())
                .inspect(|bytes| got.bytes += bytes.len() as u64)
                .and_then(|bytes| verify(&bytes, got.product, run, hour).map(|()| bytes));
            let why = match answer {
                Ok(bytes) => keep(forecasts, &bytes)?,
                Err(why) => Some(why),
            };
            if let Some(why) = why {
                got.failed = Some((hour, why));
                return Ok(());
            }
            got.hours.push(hour);
            self.told(1);
        }
        // All the hours before it are in, so it is kept even when the caller has just said stop.
        match keep(forecasts, &held)? {
            Some(why) => got.failed = Some((last, why)),
            None => got.hours.push(last),
        }
        Ok(())
    }

    /// Tells the caller how far it is, and hears whether to go on.
    fn told(&mut self, answered: usize) {
        self.done += answered;
        // The last answer leaves nothing to stop.
        if !(self.progress)(self.done, self.total) && self.done < self.total {
            self.stopped = true;
        }
    }

    fn answer(
        &mut self,
        product: Product,
        run: i64,
        hour: u32,
    ) -> Result<Vec<u8>, download::Failed> {
        if self.asked {
            pause(self.source.pause);
        }
        self.asked = true;
        let address = format!(
            "{}/{}",
            self.source.address,
            query(product, run, hour, self.area)
        );
        download::get(&self.agent, &address, MOST_BYTES)
    }
}

// The requests are spaced out, as the server asks of its clients.
#[allow(clippy::disallowed_methods)]
fn pause(length: Duration) {
    std::thread::sleep(length);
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
            "var_UGRD=on&var_VGRD=on&var_GUST=on&var_PRMSL=on&lev_10_m_above_ground=on\
             &lev_surface=on&lev_mean_sea_level=on",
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
fn verify(bytes: &[u8], product: Product, run: i64, hour: u32) -> Result<(), String> {
    let refused = |why: grib::Refusal| super::refused(why).to_string();
    let file = grib::read(bytes).map_err(refused)?;
    let wanted: &[Quantity] = match product {
        Product::Wind => &[
            Quantity::WindEastward,
            Quantity::WindNorthward,
            Quantity::Gust,
            Quantity::Pressure,
        ],
        Product::Waves => &[
            Quantity::WaveHeight,
            Quantity::PrimaryWaveDirection,
            Quantity::PrimaryWavePeriod,
        ],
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
fn keep(forecasts: &mut Forecasts, bytes: &[u8]) -> Result<Option<String>, ForecastError> {
    match forecasts.import(bytes) {
        Ok(_) => Ok(None),
        Err(why @ ForecastError::Refused(_)) => Ok(Some(why.to_string())),
        Err(error) => Err(error),
    }
}
