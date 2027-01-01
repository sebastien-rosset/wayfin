//! SPEC-0289, criterion 8, and SPEC-0294, criterion 2: text is drawn from the committed fonts
//! alone.

use glyphon::fontdb::{Style, Weight};

#[test]
fn the_only_fonts_are_the_committed_ones() {
    let fonts = super::fonts();
    let mut faces: Vec<_> = fonts
        .db()
        .faces()
        .map(|face| {
            assert_eq!(face.families[0].0, super::FAMILY);
            (face.weight.0, face.style == Style::Italic)
        })
        .collect();
    faces.sort_unstable();
    assert_eq!(
        faces,
        [
            (Weight::LIGHT.0, false),
            (Weight::NORMAL.0, false),
            (Weight::NORMAL.0, true)
        ]
    );
}
