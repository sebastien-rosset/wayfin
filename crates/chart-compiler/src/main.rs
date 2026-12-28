//! Chart compiler.

use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use chart::report::{Line, write};
use chart_compiler::compile::{CompileError, Report, compile, compile_each, imported};

const USAGE: &str =
    "usage: chart-compiler compile [--report] <exchange set folder> <data directory>";

#[allow(clippy::print_stderr)]
fn main() -> ExitCode {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    let report = args.get(1).is_some_and(|arg| arg == "--report");
    if report {
        args.remove(1);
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
    if let Err(error) = std::fs::create_dir_all(data) {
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

/// Writes one line of the report and sends it on at once.
fn say(line: &Line) {
    let mut out = std::io::stdout().lock();
    // With no one left to read, the cells are still to be compiled.
    let _ = writeln!(out, "{}", write(line)).and_then(|()| out.flush());
}

/// Compiles with the report of SPEC-0198 on standard output. A report that ends with `done` or
/// with why it did not is a success of the process, whatever became of the cells.
fn reported(folder: &Path, data: &Path) -> ExitCode {
    let compiled = std::fs::create_dir_all(data)
        .map_err(|error| Line::Store(format!("{}: {error}", data.display())))
        .and_then(|()| {
            compile_each(folder, data, &mut |entry| {
                say(&Line::Cell(imported(&entry)))
            })
            .map_err(|error| match error {
                CompileError::Store(why) => Line::Store(format!("{why:?}")),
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
