//! The lines in which `chart-compiler compile --report` says what it did (SPEC-0198). The engine
//! reads them from the compiler's process. So are its answers about S-63 permits (SPEC-0218).

#[cfg(test)]
mod tests;

use engine_api::{
    Area, ChartCertificate, ChartImported, ChartOutcome, ChartPermit, PermitImported, PermitState,
    RasterChart,
};

use crate::model::{Behind, Staleness};

/// One line of a report.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// A cell is done.
    Cell(ChartImported),
    /// Every cell is done.
    Done,
    /// The folder is not an exchange set that can be read.
    NotASet(String),
    /// The store cannot be used.
    Store(String),
    /// The user permit of the system.
    UserPermit(String),
    /// An installed permit.
    Permit(ChartPermit),
    /// A record of an added permit file.
    Record(PermitImported),
    /// The credentials are not there or cannot be read.
    Credentials(String),
    /// The file is not a permit file.
    NotAPermitFile(String),
    /// The installed certificate.
    Certificate(ChartCertificate),
    /// The file is not a certificate.
    NotACertificate(String),
    /// A raster chart was added.
    Raster(RasterChart),
    /// The file is not a raster chart that can be added.
    NotARaster(String),
}

const STATES: [(PermitState, &str); 3] = [
    (PermitState::Valid, "valid"),
    (PermitState::Expiring, "expiring"),
    (PermitState::Expired, "expired"),
];

const STALENESS: [Staleness; 8] = [
    Staleness::Missing,
    Staleness::Sequence,
    Staleness::Checksum,
    Staleness::Damaged,
    Staleness::OtherCell,
    Staleness::NewEdition,
    Staleness::PermitExpired,
    Staleness::Listed,
];

/// A field as it stands in a line: no tab or line end in it.
fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unescaped(field: &str) -> Option<String> {
    let mut text = String::with_capacity(field.len());
    let mut characters = field.chars();
    while let Some(character) = characters.next() {
        text.push(match character {
            '\\' => match characters.next()? {
                '\\' => '\\',
                't' => '\t',
                'n' => '\n',
                'r' => '\r',
                _ => return None,
            },
            '\r' | '\n' => return None,
            other => other,
        });
    }
    Some(text)
}

/// The line of a report, without its end.
#[must_use]
pub fn write(line: &Line) -> String {
    let cell = match line {
        Line::Done => return "done".to_owned(),
        Line::NotASet(why) => return format!("set\t{}", escaped(why)),
        Line::Store(why) => return format!("store\t{}", escaped(why)),
        Line::UserPermit(permit) => return format!("user-permit\t{}", escaped(permit)),
        Line::Credentials(why) => return format!("credentials\t{}", escaped(why)),
        Line::NotAPermitFile(why) => return format!("permit-file\t{}", escaped(why)),
        Line::NotACertificate(why) => return format!("certificate-file\t{}", escaped(why)),
        Line::Certificate(certificate) => {
            let (year, month, day) = certificate.expires;
            return format!(
                "certificate\t{}\t{year}\t{month}\t{day}\t{}",
                escaped(&certificate.subject),
                u8::from(certificate.expired)
            );
        }
        Line::Record(record) => {
            let refused = record.refused.as_deref().unwrap_or_default();
            return format!("record\t{}\t{}", escaped(&record.cell), escaped(refused));
        }
        Line::Permit(permit) => {
            let (year, month, day) = permit.expires;
            let state = STATES.iter().find(|(one, _)| *one == permit.state);
            return format!(
                "permit\t{}\t{}\t{year}\t{month}\t{day}\t{}",
                escaped(&permit.cell),
                escaped(&permit.server),
                state.map_or("expired", |(_, name)| name)
            );
        }
        Line::NotARaster(why) => return format!("raster-file\t{}", escaped(why)),
        Line::Raster(chart) => {
            let scale = chart
                .scale
                .map_or_else(String::new, |scale| scale.to_string());
            let Area {
                south,
                north,
                west,
                east,
            } = chart.bounds;
            return format!(
                "raster\t{}\t{}\t{scale}\t{south}\t{north}\t{west}\t{east}\t{}\t{}",
                escaped(&chart.number),
                escaped(&chart.name),
                chart.min_zoom,
                chart.max_zoom
            );
        }
        Line::Cell(cell) => cell,
    };
    let (outcome, marked, why) = match &cell.outcome {
        ChartOutcome::Added => ("added", false, ""),
        ChartOutcome::Replaced => ("replaced", false, ""),
        ChartOutcome::Older { marked } => ("older", *marked, ""),
        ChartOutcome::Removed => ("removed", false, ""),
        ChartOutcome::Cancelled => ("cancelled", false, ""),
        ChartOutcome::Withdrawn => ("withdrawn", false, ""),
        ChartOutcome::Refused { marked, why } => ("refused", *marked, why.as_str()),
        ChartOutcome::UpdatesOnly { marked } => ("updates-only", *marked, ""),
    };
    let (next, staleness) = cell.behind.map_or_else(Default::default, |behind| {
        (behind.next.to_string(), format!("{:?}", behind.why))
    });
    let mut fields = vec![
        "cell".to_owned(),
        escaped(&cell.name),
        outcome.to_owned(),
        u8::from(marked).to_string(),
        escaped(why),
        next,
        staleness,
    ];
    fields.extend(cell.warnings.iter().map(|warning| escaped(warning)));
    fields.join("\t")
}

/// The line that `text` is, if it is one.
#[must_use]
pub fn read(text: &str) -> Option<Line> {
    let mut fields = text.split('\t');
    let line = match fields.next()? {
        "done" => Line::Done,
        "set" => Line::NotASet(unescaped(fields.next()?)?),
        "store" => Line::Store(unescaped(fields.next()?)?),
        "user-permit" => Line::UserPermit(unescaped(fields.next()?)?),
        "credentials" => Line::Credentials(unescaped(fields.next()?)?),
        "permit-file" => Line::NotAPermitFile(unescaped(fields.next()?)?),
        "certificate-file" => Line::NotACertificate(unescaped(fields.next()?)?),
        "certificate" => Line::Certificate(ChartCertificate {
            subject: unescaped(fields.next()?)?,
            expires: (
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
            ),
            expired: flag(fields.next()?)?,
        }),
        "record" => {
            let cell = unescaped(fields.next()?)?;
            let why = unescaped(fields.next()?)?;
            Line::Record(PermitImported {
                cell,
                refused: (!why.is_empty()).then_some(why),
            })
        }
        "permit" => Line::Permit(ChartPermit {
            cell: unescaped(fields.next()?)?,
            server: unescaped(fields.next()?)?,
            expires: (
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
                fields.next()?.parse().ok()?,
            ),
            state: {
                let name = fields.next()?;
                STATES.iter().find(|(_, one)| *one == name)?.0
            },
        }),
        "raster-file" => Line::NotARaster(unescaped(fields.next()?)?),
        "raster" => Line::Raster(RasterChart {
            number: unescaped(fields.next()?)?,
            name: unescaped(fields.next()?)?,
            scale: match fields.next()? {
                "" => None,
                scale => Some(scale.parse().ok()?),
            },
            bounds: Area {
                south: fields.next()?.parse().ok()?,
                north: fields.next()?.parse().ok()?,
                west: fields.next()?.parse().ok()?,
                east: fields.next()?.parse().ok()?,
            },
            min_zoom: fields.next()?.parse().ok()?,
            max_zoom: fields.next()?.parse().ok()?,
        }),
        "cell" => return cell(fields).map(Line::Cell),
        _ => return None,
    };
    fields.next().is_none().then_some(line)
}

fn flag(field: &str) -> Option<bool> {
    match field {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

fn cell<'a>(mut fields: impl Iterator<Item = &'a str>) -> Option<ChartImported> {
    let name = unescaped(fields.next()?)?;
    let outcome = fields.next()?;
    let marked = flag(fields.next()?)?;
    let why = unescaped(fields.next()?)?;
    let outcome = match outcome {
        "added" => ChartOutcome::Added,
        "replaced" => ChartOutcome::Replaced,
        "older" => ChartOutcome::Older { marked },
        "removed" => ChartOutcome::Removed,
        "cancelled" => ChartOutcome::Cancelled,
        "withdrawn" => ChartOutcome::Withdrawn,
        "refused" => ChartOutcome::Refused { marked, why },
        "updates-only" => ChartOutcome::UpdatesOnly { marked },
        _ => return None,
    };
    let behind = match (fields.next()?, fields.next()?) {
        ("", "") => None,
        (next, why) => Some(Behind {
            next: next.parse().ok()?,
            why: STALENESS
                .into_iter()
                .find(|one| format!("{one:?}") == why)?,
        }),
    };
    Some(ChartImported {
        name,
        outcome,
        behind,
        warnings: fields.map(unescaped).collect::<Option<_>>()?,
    })
}
