//! SPEC-0289, criterion 8: text is drawn from the committed font alone.

#[test]
fn the_only_font_is_the_committed_one() {
    let fonts = super::fonts();
    let faces: Vec<_> = fonts.db().faces().collect();
    assert_eq!(faces.len(), 1);
    assert_eq!(faces[0].families[0].0, super::FAMILY);
}
