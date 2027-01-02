//! Chart compiler.

use std::ffi::OsString;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::ExitCode;

use chart::report::{Line, write};
use chart_compiler::certificate::{install_certificate, installed_certificate};
use chart_compiler::compile::{CompileError, Report, compile, compile_each, imported};
use chart_compiler::raster::{RasterFailure, add_raster};
use chart_compiler::s63::{add_permits, permits, remove_credentials, set_credentials, user_permit};
use engine_api::{CertificateError, PermitError};
use secrets::Secrets;

const USAGE: &str =
    "usage: chart-compiler compile [--report] <exchange set folder> <data directory>
       chart-compiler set-credentials <data directory>   (the credentials on its input, as TOML)
       chart-compiler remove-credentials <data directory>
       chart-compiler user-permit <data directory>
       chart-compiler add-permits <PERMIT.TXT> <data directory>
       chart-compiler permits <data directory>
       chart-compiler add-raster <KAP or GeoTIFF file> <data directory>";

#[allow(clippy::print_stderr)]
fn main() -> ExitCode {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    let report = args.get(1).is_some_and(|arg| arg == "--report");
    if report {
        args.remove(1);
    }
    if let Some(done) = raster_command(&args) {
        return done;
    }
    if let Some(done) = certificate_command(&args) {
        return done;
    }
    if let Some(done) = permit_command(&args) {
        return done;
    }
    let [command, folder, data] = args.as_slice() else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    if command != "compile" {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }
    let (folder, data) = (Path::new(folder), Path::new(data));
    if report {
        return reported(folder, data);
    }
    if let Err(error) = chart_compiler::private_directory(data) {
        eprintln!("{}: {error}", data.display());
        return ExitCode::FAILURE;
    }
    match compile(folder, data) {
        Ok(report) => {
            print(&report);
            if report.failed() {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(error) => {
            eprintln!("not compiled: {error:?}");
            ExitCode::FAILURE
        }
    }
}

/// Adding a raster chart (SPEC-0237), answered in the lines of a report; none if the arguments are
/// not that.
fn raster_command(args: &[OsString]) -> Option<ExitCode> {
    let [command, file, data] = args else {
        return None;
    };
    if command != "add-raster" {
        return None;
    }
    let data = Path::new(data);
    let added = chart_compiler::private_directory(data)
        .map_err(|error| RasterFailure::Store(error.to_string()))
        .and_then(|()| add_raster(Path::new(file), data));
    let (line, code) = match added {
        Ok(chart) => (Line::Raster(chart), ExitCode::SUCCESS),
        Err(RasterFailure::Refused(why)) => (Line::NotARaster(why), ExitCode::FAILURE),
        Err(RasterFailure::Store(why)) => (Line::Store(why), ExitCode::FAILURE),
    };
    let mut out = std::io::stdout().lock();
    // A reader that has gone away cannot be told anything.
    let _ = writeln!(out, "{}", write(&line));
    Some(code)
}

/// Reads the credentials from the input and keeps them, and says by which user permit a reseller
/// will know them. What holds them is said beside the report.
fn given_credentials(data: &Path) -> Result<Option<String>, PermitError> {
    let mut text = String::new();
    // One longer than any credentials is refused, not cut.
    std::io::stdin()
        .take(1 << 16)
        .read_to_string(&mut text)
        .map_err(|error| PermitError::Credentials(error.to_string()))?;
    let holder = set_credentials(&Secrets::new(data), &text)?;
    // Nothing is lost when nobody reads it.
    let _ = writeln!(std::io::stderr(), "the credentials are kept in {holder}");
    user_permit(data)
}

/// The commands about S-63 permits (SPEC-0218), answered in the lines of a report; none if the
/// arguments are not one.
fn permit_command(args: &[OsString]) -> Option<ExitCode> {
    let lines = match args {
        [command, data] if command == "set-credentials" => given_credentials(Path::new(data))
            .map(|permit| permit.into_iter().map(Line::UserPermit).collect::<Vec<_>>()),
        [command, data] if command == "remove-credentials" => {
            remove_credentials(&Secrets::new(Path::new(data))).map(|()| Vec::new())
        }
        [command, data] if command == "user-permit" => user_permit(Path::new(data))
            .map(|permit| permit.into_iter().map(Line::UserPermit).collect::<Vec<_>>()),
        [command, data] if command == "permits" => {
            permits(Path::new(data)).map(|all| all.into_iter().map(Line::Permit).collect())
        }
        [command, file, data] if command == "add-permits" => {
            add_permits(Path::new(file), Path::new(data))
                .map(|all| all.into_iter().map(Line::Record).collect())
        }
        _ => return None,
    };
    match lines {
        Ok(lines) => {
            for line in &lines {
                say(line);
            }
            say(&Line::Done);
        }
        Err(PermitError::Credentials(why)) => say(&Line::Credentials(why)),
        Err(PermitError::NotAPermitFile(why)) => say(&Line::NotAPermitFile(why)),
        Err(error) => say(&Line::Store(error.to_string())),
    }
    Some(ExitCode::SUCCESS)
}

/// The commands about the certificate (SPEC-0213), answered in the lines of a report; none if
/// the arguments are not one.
fn certificate_command(args: &[OsString]) -> Option<ExitCode> {
    let answer = match args {
        [command, data] if command == "certificate" => installed_certificate(Path::new(data)),
        [command, file, data] if command == "install-certificate" => {
            install_certificate(Path::new(file), Path::new(data)).map(Some)
        }
        _ => return None,
    };
    match answer {
        Ok(certificate) => {
            if let Some(certificate) = certificate {
                say(&Line::Certificate(certificate));
            }
            say(&Line::Done);
        }
        Err(CertificateError::NotACertificate(why)) => say(&Line::NotACertificate(why)),
        Err(CertificateError::Store(why)) => say(&Line::Store(why)),
        Err(error) => say(&Line::Store(error.to_string())),
    }
    Some(ExitCode::SUCCESS)
}

/// Writes one line of the report and sends it on at once.
fn say(line: &Line) {
    let mut out = std::io::stdout().lock();
    // With no one left to read, the cells are still to be compiled.
    let _ = writeln!(out, "{}", write(line)).and_then(|()| out.flush());
}

/// Compiles with the report of SPEC-0198 on standard output. A report that ends with `done` or
/// with why it did not is a success of the process, whatever became of the cells.
fn reported(folder: &Path, data: &Path) -> ExitCode {
    let compiled = chart_compiler::private_directory(data)
        .map_err(|error| Line::Store(format!("{}: {error}", data.display())))
        .and_then(|()| {
            compile_each(folder, data, &mut |entry| {
                say(&Line::Cell(imported(&entry)))
            })
            .map_err(|error| match error {
                CompileError::Store(why) => Line::Store(format!("{why:?}")),
                // Not the set's fault: it is kept, to be compiled another time.
                CompileError::Unpack(why) => Line::Store(why),
                CompileError::Certificate => {
                    Line::Store(format!("{:?}", CompileError::Certificate))
                }
                other => Line::NotASet(format!("{other:?}")),
            })
        });
    say(&compiled.err().unwrap_or(Line::Done));
    ExitCode::SUCCESS
}

/// A line for each cell, and one for each warning.
#[allow(clippy::print_stdout)]
fn print(report: &Report) {
    for cell in &report.cells {
        // The name is from a file: control characters must not reach the terminal.
        let name = cell.name.escape_debug();
        println!("{name}: {:?}", cell.outcome);
        if let Some(behind) = cell.behind {
            println!(
                "{name}: behind from update {} ({:?})",
                behind.next, behind.why
            );
        }
        for warning in &cell.warnings {
            println!("{name}: warning: {warning:?}");
        }
    }
    println!("{} cells", report.cells.len());
}
