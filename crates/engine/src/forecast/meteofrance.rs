//! Météo-France's packages, read message by message (SPEC-0223).

use std::collections::HashMap;

use engine_api::utc_text;
use ingest::grib::{self, Quantity};

use super::line::Line;
use crate::download::Failed;

#[cfg(test)]
mod tests;

/// The forecast hours of each package of a run.
const GROUPS: [(u32, u32); 9] = [
    (0, 6),
    (7, 12),
    (13, 18),
    (19, 24),
    (25, 30),
    (31, 36),
    (37, 42),
    (43, 48),
    (49, 51),
];
/// The package of a run that holds a quantity: the layers of cloud are in the second.
fn package_of(quantity: Quantity) -> &'static str {
    match quantity {
        Quantity::LowCloud | Quantity::MiddleCloud | Quantity::HighCloud => "SP2",
        _ => "SP1",
    }
}

/// What is read of a message to know what it is and how long: its product is said within this.
const START: u64 = 256;
/// The largest field taken: one of the whole area is under 1 MB.
const MOST_FIELD: u64 = 5 * 1024 * 1024;
/// The most messages of a package: one of SP1 has about a hundred.
const MOST_MESSAGES: usize = 1_000;

/// The quantities asked of a forecast hour.
pub(super) fn wanted(hour: u32) -> &'static [Quantity] {
    // The gust and the total of rain are of the hours before, so hour 0 has none; nor has it
    // cloud.
    const ALL: [Quantity; 9] = [
        Quantity::WindEastward,
        Quantity::WindNorthward,
        Quantity::Pressure,
        Quantity::Gust,
        Quantity::CloudCover,
        Quantity::Precipitation,
        Quantity::LowCloud,
        Quantity::MiddleCloud,
        Quantity::HighCloud,
    ];
    if hour == 0 { &ALL[..3] } else { &ALL }
}

/// What has been read of the packages, so that no message is read twice.
#[derive(Debug, Default)]
pub(super) struct Packages(HashMap<(i64, u32, &'static str), Package>);

#[derive(Debug, Default)]
struct Package {
    /// Where the first message not yet read starts.
    next: u64,
    /// The messages read: quantity, valid time, where and how long.
    read: Vec<(Quantity, i64, u64, u64)>,
    messages: usize,
}

impl Packages {
    /// The GRIB2 messages wanted of one forecast hour, and the bytes received.
    pub(super) fn answer(
        &mut self,
        line: &mut Line<'_>,
        address: &str,
        run: i64,
        hour: u32,
    ) -> Result<(Vec<u8>, u64), Failed> {
        let (first, last) = GROUPS
            .into_iter()
            .find(|(first, last)| (*first..=*last).contains(&hour))
            .ok_or_else(|| Failed::Unusable(format!("AROME has no hour {hour}")))?;
        let time = utc_text(run);
        let time = time.replace(".000Z", "Z");
        let valid = run / 1_000 + i64::from(hour) * 3_600;
        let mut received = 0;
        let mut found = Vec::new();
        for &quantity in wanted(hour) {
            let name = package_of(quantity);
            let file = format!(
                "{address}/pnt/{time}/arome/0025/{name}/\
                 arome__0025__{name}__{first:02}H{last:02}H__{time}.grib2"
            );
            let package = self.0.entry((run, first, name)).or_default();
            loop {
                let read = package
                    .read
                    .iter()
                    .find(|read| read.0 == quantity && read.1 == valid);
                if let Some(read) = read {
                    found.push((file, read.2, read.3));
                    break;
                }
                received += package.step(line, &file)?;
            }
        }
        let mut grib = Vec::new();
        for (file, offset, length) in found {
            // The package is there: a field that is not is a failure, not another run.
            let field = line.get_range(&file, offset, length).map_err(there)?;
            received += length;
            grib.extend(field);
        }
        Ok((grib, received))
    }
}

impl Package {
    /// Reads the start of the next message; the bytes received.
    fn step(&mut self, line: &mut Line<'_>, file: &str) -> Result<u64, Failed> {
        let lacks = || Failed::Unusable("the package lacks a quantity asked for".to_owned());
        if self.messages == MOST_MESSAGES {
            return Err(Failed::TooLarge);
        }
        let start = line
            .get_start(file, self.next, START)
            .map_err(|why| match why {
                // Past the end of the file.
                Failed::Status(416) => lacks(),
                // The first request says whether the run is there.
                why if self.next == 0 => why,
                why => there(why),
            })?;
        let heading = grib::heading(&start)
            .map_err(|_| Failed::Unusable("the package cannot be read".to_owned()))?;
        if let Some(quantity) = heading.quantity {
            if heading.length > MOST_FIELD && wanted(1).contains(&quantity) {
                return Err(Failed::TooLarge);
            }
            self.read
                .push((quantity, heading.valid, self.next, heading.length));
        }
        self.next = self.next.checked_add(heading.length).ok_or_else(lacks)?;
        self.messages += 1;
        Ok(start.len() as u64)
    }
}

/// A status for a file that is known to be there is an answer that cannot be used.
fn there(why: Failed) -> Failed {
    match why {
        Failed::Status(_) => Failed::Unusable(why.to_string()),
        why => why,
    }
}
