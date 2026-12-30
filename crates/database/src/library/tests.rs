//! SPEC-0103, criterion 20.

use super::*;

#[test]
fn an_export_is_refused_only_past_the_limit() {
    assert_eq!(fitting("ab".to_owned(), 2), Ok("ab".to_owned()));
    assert_eq!(fitting("abc".to_owned(), 2), Err(LibraryError::TooLarge));
}
