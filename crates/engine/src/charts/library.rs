//! Adding and removing charts (SPEC-0198) and S-63 permits (SPEC-0218): the compiler run as its
//! own process, and its report read.

use std::ffi::OsStr;
use std::io::{BufRead as _, BufReader, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::time::Duration;

use chart::report::{Line, read};
use engine_api::{
    ChartChange, ChartImportError, ChartImported, ChartPermit, ChartQueryError, PermitError,
    PermitImported, Stop,
};

/// The most bytes that one line of a report may have.
const MAX_LINE: u64 = 1 << 20;

/// How many lines of a report are read before the client has taken them.
const LINES_AHEAD: usize = 64;

/// How often a stop is looked for while the compiler says nothing.
const LOOK_EVERY: Duration = Duration::from_millis(100);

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

    /// Runs a command about permits and reads its answer, up to the line that says it is done.
    fn ask(&self, args: &[&OsStr]) -> Result<Vec<Line>, PermitError> {
        let not_run = |error: std::io::Error| PermitError::NoCompiler(error.to_string());
        let output = Command::new(self.compiler().map_err(not_run)?)
            .args(args)
            .arg(&self.data)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(not_run)?;
        let stopped = || PermitError::Stopped(output.status.to_string());
        let text = std::str::from_utf8(&output.stdout).map_err(|_| stopped())?;
        let mut lines = Vec::new();
        for line in text.split_terminator('\n') {
            match read(line).ok_or_else(stopped)? {
                Line::Done => return Ok(lines),
                Line::Credentials(why) => return Err(PermitError::Credentials(why)),
                Line::NotAPermitFile(why) => return Err(PermitError::NotAPermitFile(why)),
                Line::Store(why) => return Err(PermitError::Store(why)),
                line => lines.push(line),
            }
        }
        Err(stopped())
    }
}

impl ChartChange for Library {
    fn add_set(
        &mut self,
        folder: &Path,
        progress: &mut dyn FnMut(&ChartImported),
        stop: &Stop,
    ) -> Result<Vec<ChartImported>, ChartImportError> {
        let mut done = Vec::new();
        if stop.stopped() {
            return Err(ChartImportError::Cancelled { done });
        }
        let not_run = |error: std::io::Error| ChartImportError::NoCompiler(error.to_string());
        let mut child = Command::new(self.compiler().map_err(not_run)?)
            .args(["compile", "--report"])
            .args([folder, &self.data])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(not_run)?;
        // The report is read on a thread of its own, so that a stop is heard while the compiler
        // says nothing.
        let (send, lines) = mpsc::sync_channel(LINES_AHEAD);
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || report(out, &send));
        }
        let end = loop {
            if stop.stopped() {
                // Neither can fail in a way that changes the answer.
                let _ = child.kill();
                let _ = child.wait();
                // What it had said by then is done, and in the store.
                while let Ok(Line::Cell(cell)) = lines.recv_timeout(LOOK_EVERY) {
                    progress(&cell);
                    done.push(cell);
                }
                return Err(ChartImportError::Cancelled { done });
            }
            match lines.recv_timeout(LOOK_EVERY) {
                Ok(Line::Cell(cell)) => {
                    progress(&cell);
                    done.push(cell);
                }
                Ok(end) => break Some(end),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break None,
            }
        };
        // A compiler that says what is not a report may not end by itself.
        if end.is_none() {
            let _ = child.kill();
        }
        let status = child.wait();
        match end {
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

    fn user_permit(&mut self) -> Result<Option<String>, PermitError> {
        let lines = self.ask(&["user-permit".as_ref()])?;
        Ok(lines.into_iter().find_map(|line| match line {
            Line::UserPermit(permit) => Some(permit),
            _ => None,
        }))
    }

    fn add_permits(&mut self, file: &Path) -> Result<Vec<PermitImported>, PermitError> {
        let lines = self.ask(&["add-permits".as_ref(), file.as_os_str()])?;
        Ok(lines
            .into_iter()
            .filter_map(|line| match line {
                Line::Record(record) => Some(record),
                _ => None,
            })
            .collect())
    }

    fn permits(&mut self) -> Result<Vec<ChartPermit>, PermitError> {
        let lines = self.ask(&["permits".as_ref()])?;
        Ok(lines
            .into_iter()
            .filter_map(|line| match line {
                Line::Permit(permit) => Some(permit),
                _ => None,
            })
            .collect())
    }

    fn remove(&mut self, name: &str) -> Result<bool, ChartQueryError> {
        database::chart::Charts::open(&self.data)
            .and_then(|mut charts| charts.remove(name))
            .map_err(super::told)
    }
}

/// Reads the report and sends each line, up to the one that ends it. It sends no more when the
/// report stops, or says what is not a line, before one.
fn report(out: impl std::io::Read, send: &SyncSender<Line>) {
    let mut out = BufReader::new(out);
    let mut next = || {
        let mut line = Vec::new();
        out.by_ref()
            .take(MAX_LINE)
            .read_until(b'\n', &mut line)
            .ok()?;
        // A line without its end was cut off.
        read(std::str::from_utf8(line.strip_suffix(b"\n")?).ok()?)
    };
    while let Some(line) = next() {
        let last = !matches!(line, Line::Cell(_));
        if send.send(line).is_err() || last {
            return;
        }
    }
}
