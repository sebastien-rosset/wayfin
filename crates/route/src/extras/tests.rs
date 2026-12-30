//! SPEC-0103, criteria 15 and 16.

use engine_api::{Extras, Invalid, Link};

use super::*;

fn full() -> Extras {
    Extras {
        elevation: Some(-1.5),
        time: Some(1_700_000_000_250),
        symbol: "Anchor".into(),
        kind: "mooring".into(),
        comment: "line one\nline two".into(),
        note: "at the point".into(),
        links: vec![
            Link {
                href: "https://example.org/a?b=1&c=\"2\"".into(),
                text: "Pilot book".into(),
                kind: "text/html".into(),
            },
            Link {
                href: "b".into(),
                ..Link::default()
            },
        ],
    }
}

#[test]
fn what_is_encoded_is_decoded() {
    for extras in [
        full(),
        Extras {
            symbol: "x".into(),
            ..Extras::default()
        },
    ] {
        let text = encode(&extras).unwrap();
        assert_eq!(decode(&text), Some(extras));
    }
    assert_eq!(encode(&Extras::default()), None);
    for bad in [
        "",
        "a",
        "x\u{1f}\u{1f}\u{1f}\u{1f}\u{1f}",
        "\u{1f}x\u{1f}\u{1f}\u{1f}\u{1f}",
    ] {
        assert_eq!(decode(bad), None, "{bad:?}");
    }
    assert_eq!(decode("\u{1f}\u{1f}\u{1f}\u{1f}\u{1f}\u{1e}a"), None);
}

/// Puts a value that may not be saved in one field; it is given a long text.
type Spoil = fn(&mut Extras, &str);

#[test]
fn a_field_that_may_not_be_saved_is_named_and_can_be_left_out() {
    let long = "x".repeat(10_001);
    let link = Link {
        href: "a".into(),
        ..Link::default()
    };
    let cases: [(&str, Spoil); 6] = [
        ("elevation", |e, _| e.elevation = Some(f64::INFINITY)),
        ("symbol", |e, long| e.symbol = long[..201].into()),
        ("type", |e, _| e.kind = "\u{1}".into()),
        ("comment", |e, long| e.comment = long.into()),
        ("point note", |e, long| e.note = long.into()),
        ("link", |e, _| e.links[1].href = " ".into()),
    ];
    for (field, spoil) in cases {
        let mut extras = full();
        spoil(&mut extras, &long);
        assert_eq!(check(&extras), Err(Invalid(field)));
        assert_eq!(keep(&mut extras), 1, "{field}");
        assert_eq!(check(&extras), Ok(()), "{field}");
    }
    let mut many = Extras {
        links: vec![link; MAX_LINKS + 2],
        ..Extras::default()
    };
    assert_eq!(check(&many), Err(Invalid("link")));
    assert_eq!(keep(&mut many), 2);
    assert_eq!(many.links.len(), MAX_LINKS);
    assert_eq!(check(&full()), Ok(()));
}
