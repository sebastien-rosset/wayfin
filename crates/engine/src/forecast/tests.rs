#![allow(clippy::panic)]

use engine_api::ForecastError;

use super::contained;

/// SPEC-0261, criterion 7: a reader that fails refuses the file and does not end the program.
#[test]
fn a_reader_that_panics_refuses_the_file() {
    let failed = contained::<()>(|| panic!("as a defect in the reader would"));
    assert!(matches!(failed, Err(ForecastError::Refused(why)) if why.contains("reader failed")));
}
