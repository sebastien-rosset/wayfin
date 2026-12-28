//! Adding and removing charts (SPEC-0198): the compiler run as its own process, and its report
//! read.

use std::io::{BufRead as _, BufReader, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use chart::report::{Line, read};
use engine_api::{ChartChange, ChartImportError, ChartImported, ChartQueryError};

/// The most bytes that one line of a report may have.
const MAX_LINE: u64 = 1 << 20;

/// The charts of one data directory, changed.
#[derive(Debug)]
pub(crate) struct Library {
    data: PathBuf,
    compiler: Option<PathBuf>,
}

impl Library {
    pub(crate) fn new(data: &Path, compiler: Option<&Path>) -> Self {
        Self {
            data: data.to_owned(),
            compiler: compiler.map(Path::to_owned),
        }
    }

    /// The compiler given, else the one beside this program.
    fn compiler(&self) -> std::io::Result<PathBuf> {
        if let Some(compiler) = &self.compiler {
            return Ok(compiler.clone());
        }
        let name = format!("chart-compiler{}", std::env::consts::EXE_SUFFIX);
        Ok(std::env::current_exe()?.with_file_name(name))
    }
}

impl ChartChange for Library {
    fn add_set(&mut self, folder: &Path) -> Result<Vec<ChartImported>, ChartImportError> {
        let not_run = |error: std::io::Error| ChartImportError::NoCompiler(error.to_string());
        let mut child = Command::new(self.compiler().map_err(not_run)?)
            .args(["compile", "--report"])
            .args([folder, &self.data])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(not_run)?;
        let mut done = Vec::new();
        let end = child.stdout.take().map(|out| report(out, &mut done));
        // A compiler that says what is not a report may not end by itself.
        if !matches!(end, Some(Some(_))) {
            let _ = child.kill();
        }
        let status = child.wait();
        match end.flatten() {
            Some(Line::Done) => Ok(done),
            Some(Line::NotASet(why)) => Err(ChartImportError::NotAnExchangeSet(why)),
            Some(Line::Store(why)) => Err(ChartImportError::Store(why)),
            _ => Err(ChartImportError::Stopped {
                done,
                why: match status {
                    Ok(status) => status.to_string(),
                    Err(error) => error.to_string(),
                },
            }),
        }
    }

    fn remove(&mut self, name: &str) -> Result<bool, ChartQueryError> {
        database::chart::Charts::open(&self.data)
            .and_then(|mut charts| charts.remove(name))
            .map_err(super::told)
    }
}

/// Reads the report: each cell into `done`, and the line that ends it. None when it stops, or
/// says what is not a line, before one.
fn report(out: impl std::io::Read, done: &mut Vec<ChartImported>) -> Option<Line> {
    let mut out = BufReader::new(out);
    loop {
        let mut line = Vec::new();
        out.by_ref()
            .take(MAX_LINE)
            .read_until(b'\n', &mut line)
            .ok()?;
        // A line without its end was cut off.
        let line = std::str::from_utf8(line.strip_suffix(b"\n")?).ok()?;
        match read(line)? {
            Line::Cell(cell) => done.push(cell),
            end => return Some(end),
        }
    }
}
