//! Plugin host: runs WebAssembly plugins in a separate low-privilege process.

#[allow(clippy::print_stderr)]
fn main() -> std::process::ExitCode {
    eprintln!("plugin-host: not implemented yet (see adr/0005-plugin-interface.md)");
    std::process::ExitCode::FAILURE
}
