//! SPEC-0103, criterion 20.

use super::*;

#[test]
fn an_export_is_refused_only_past_the_limit() {
    assert_eq!(fitting("ab".to_owned(), 2), Ok("ab".to_owned()));
    assert_eq!(fitting("abc".to_owned(), 2), Err(LibraryError::TooLarge));
}

#[test]
fn an_add_that_fails_leaves_what_another_add_is_writing() {
    // SPEC-0103, criterion 18.
    let data = std::env::temp_dir().join(format!("library-two-adds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    let mut library = Library::open(&data).expect("open");
    let id = Id::parse(&"1".repeat(32)).expect("id");
    let other = crate::store::change(&mut library.connection, |change| {
        insert_track(change, &id, "other", false, false)
    });
    assert!(other.is_ok());
    let track = Track {
        name: "mine".into(),
        segments: vec![vec![LoggedPoint {
            position: geodesy::Position::from_degrees(1.0, 2.0).expect("position"),
            time: None,
        }]],
    };
    assert!(
        long::add(
            &mut library.connection,
            &data,
            &track,
            Some(id),
            &mut |_| {}
        )
        .is_err()
    );
    let rows: i64 = library
        .connection
        .query_row("SELECT COUNT(*) FROM track", [], |row| row.get(0))
        .expect("count");
    assert_eq!(rows, 1);
    let _ = std::fs::remove_dir_all(&data);
}
