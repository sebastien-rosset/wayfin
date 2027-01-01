//! The app on a computer.

use std::path::PathBuf;
use std::process::ExitCode;

use slint::wgpu_30::WGPUConfiguration;

fn app() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args_os().skip(1);
    let data = match (arguments.next(), arguments.next(), arguments.next()) {
        (None, ..) => engine::default_directory().ok_or("no data directory; use --data-dir")?,
        (Some(flag), Some(directory), None) if flag == "--data-dir" => PathBuf::from(directory),
        _ => return Err("usage: head [--data-dir DIRECTORY]".into()),
    };
    slint::BackendSelector::new()
        .require_wgpu_30(WGPUConfiguration::default())
        .select()?;
    head::run(&data, None)
}

#[allow(clippy::print_stderr)]
fn main() -> ExitCode {
    match app() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("head: {error}");
            ExitCode::FAILURE
        }
    }
}
