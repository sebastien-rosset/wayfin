//! Chart compiler.

use std::path::Path;
use std::process::ExitCode;

use chart_compiler::compile::{Report, compile};

const USAGE: &str = "usage: chart-compiler compile <exchange set folder> <data directory>";

#[allow(clippy::print_stderr, clippy::print_stdout)]
fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [command, folder, data] = args.as_slice() else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    if command != "compile" {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }
    let data = Path::new(data);
    if let Err(error) = std::fs::create_dir_all(data) {
        eprintln!("{}: {error}", data.display());
        return ExitCode::FAILURE;
    }
    match compile(Path::new(folder), data) {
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
