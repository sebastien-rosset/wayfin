use super::{Catalogue, Defined, Lines};

fn line<'a>(doodson: Option<[i8; 7]>, members: &[(&'a str, f64)]) -> Defined<'a> {
    Defined {
        doodson,
        members: members.to_vec(),
        aliases: Vec::new(),
    }
}

// SPEC-0257, criteria 2 and 4
#[test]
fn a_line_made_of_lines_adds_their_arguments_and_takes_their_corrections() {
    let mut common = Lines::default();
    common.add("MA2", line(Some([2, 0, -1, 0, 0, 0, 0]), &[]));
    common.add("C", line(None, &[("MA2", 1.0), ("M2", 1.0)]));
    // Endless, and very wide without a single correction.
    common.add("LOOP", line(None, &[("LOOP", 1.0)]));
    common.add("NOTHING", line(Some([0; 7]), &[]));
    let wide: Vec<_> = (0..16).map(|_| ("WIDE", 1.0)).collect();
    common.add("WIDE", line(Some([0; 7]), &wide));
    let own = Lines::default();
    let mut catalogue = Catalogue {
        own: &own,
        common: &common,
        visits: 0,
    };
    let compound = catalogue.line("C").expect("a line");
    // MA2 has no correction, and M2 gives its own.
    assert_eq!(compound.doodson, [4, 0, -1, 0, 0, 0, 0]);
    assert_eq!(compound.members, [("M2".to_owned(), 1.0)]);
    for refused in ["LOOP", "WIDE", "absent"] {
        assert!(catalogue.line(refused).is_none(), "{refused}");
    }
    // A source's own line replaces the file's.
    let mut own = Lines::default();
    own.add("MA2", line(Some([2, 1, 0, 0, 0, 0, 0]), &[]));
    let mut catalogue = Catalogue {
        own: &own,
        common: &common,
        visits: 0,
    };
    assert_eq!(
        catalogue.line("MA2").expect("a line").doodson,
        [2, 1, 0, 0, 0, 0, 0]
    );
}
