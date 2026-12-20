//! Native head.

#[allow(clippy::print_stderr)]
fn main() -> std::process::ExitCode {
    eprintln!("head: UI toolkit pending (see adr/0004-ui-toolkit.md)");
    std::process::ExitCode::FAILURE
}
