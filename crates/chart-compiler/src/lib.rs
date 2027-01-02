//! Chart compiler: the readers of chart files. It runs as its own process, so that a bad file may
//! crash it and never the engine.

pub mod certificate;
pub mod compile;
pub mod geotiff;
pub mod kap;
pub mod raster;
pub mod s100;
pub mod s101;
pub mod s57;
pub mod s63;
pub mod tiles;
mod utm;

use std::path::Path;

/// Makes the data directory, or one in it, for its owner only (SPEC-0311, criterion 15); one that
/// is there is left as it is.
///
/// # Errors
///
/// When it cannot be made.
pub fn private_directory(data: &Path) -> std::io::Result<()> {
    let mut make = std::fs::DirBuilder::new();
    make.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(data)
}
