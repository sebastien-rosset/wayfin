//! SPEC-0289, criterion 8, SPEC-0298, criterion 2, and SPEC-0303: text is drawn from the committed fonts
//! alone.

use engine_api::{PictureShape, TextAcross, TextDown, TextFace};
use glyphon::fontdb::{Style, Weight};

#[test]
fn the_only_fonts_are_the_committed_ones() {
    let fonts = super::fonts();
    assert_eq!(fonts.db().faces().count(), super::FONTS.len());
    let mut faces: Vec<_> = fonts
        .db()
        .faces()
        .filter(|face| face.families[0].0 == super::FAMILY)
        .map(|face| (face.weight.0, face.style == Style::Italic))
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

/// SPEC-0303, criterion 1.
#[test]
fn a_name_in_any_of_the_scripts_has_its_letters() {
    let mut fonts = super::fonts();
    for (script, name) in [
        ("Greek", "Πειραιάς"),
        ("Cyrillic", "Мурманск"),
        ("Han", "上海港"),
        ("Kana", "よこはまミナト"),
        ("Hangul", "부산항"),
        ("Arabic", "الإسكندرية"),
        ("Hebrew", "חיפה"),
        ("Thai", "ภูเก็ต"),
        ("Devanagari", "मुंबई"),
        ("Bengali", "চট্টগ্রাম"),
        ("Tamil", "சென்னை"),
        ("Sinhala", "කොළඹ"),
        ("Myanmar", "ရန်ကုန်"),
        ("Khmer", "ក្រុង"),
        ("Georgian", "ბათუმი"),
        ("Armenian", "Սևան"),
    ] {
        for face in [TextFace::Regular, TextFace::Italic, TextFace::Light] {
            let text = PictureShape::Text {
                at: (0.0, 0.0),
                text: name.to_owned(),
                size: 14.0,
                colour: [0, 0, 0],
                across: TextAcross::Start,
                down: TextDown::Top,
                face,
                turn: 0.0,
            };
            let laid = super::lay(&mut fonts, &text).unwrap();
            let glyphs: Vec<_> = (laid.buffer.layout_runs())
                .flat_map(|line| line.glyphs.iter().map(|glyph| glyph.glyph_id))
                .collect();
            assert!(!glyphs.is_empty(), "{script} {face:?}");
            assert!(glyphs.iter().all(|&id| id != 0), "{script} {face:?}");
        }
    }
}
