//! What is kept of a thing for other tools (SPEC-0103): its limits, and how a store writes it.

use engine_api::{Extras, Invalid, Link};

use crate::library::{MAX_NAME, MAX_NOTE, writable};

/// The most links of one thing.
pub const MAX_LINKS: usize = 16;
/// The most characters of the address of a link.
pub const MAX_HREF: usize = 2000;

fn fits(text: &str, most: usize) -> bool {
    text.chars().count() <= most && writable(text)
}

/// Whether a link may have this address.
pub(crate) fn address_fits(href: &str) -> bool {
    !href.trim().is_empty() && fits(href, MAX_HREF)
}

fn link_fits(link: &Link) -> bool {
    address_fits(&link.href) && fits(&link.text, MAX_NAME) && fits(&link.kind, MAX_NAME)
}

/// Leaves out every field that may not be saved and says how many were.
pub fn keep(extras: &mut Extras) -> usize {
    let mut left_out = 0;
    if extras.elevation.is_some_and(|metres| !metres.is_finite()) {
        extras.elevation = None;
        left_out += 1;
    }
    for (text, most) in [
        (&mut extras.symbol, MAX_NAME),
        (&mut extras.kind, MAX_NAME),
        (&mut extras.comment, MAX_NOTE),
        (&mut extras.note, MAX_NOTE),
    ] {
        if !fits(text, most) {
            text.clear();
            left_out += 1;
        }
    }
    let links = extras.links.len();
    extras.links.retain(link_fits);
    extras.links.truncate(MAX_LINKS);
    left_out + links - extras.links.len()
}

/// Whether every field may be saved.
///
/// # Errors
///
/// The first one that may not.
pub fn check(extras: &Extras) -> Result<(), Invalid> {
    let checked = [
        (extras.elevation.is_none_or(f64::is_finite), "elevation"),
        (fits(&extras.symbol, MAX_NAME), "symbol"),
        (fits(&extras.kind, MAX_NAME), "type"),
        (fits(&extras.comment, MAX_NOTE), "comment"),
        (fits(&extras.note, MAX_NOTE), "point note"),
        (
            extras.links.len() <= MAX_LINKS && extras.links.iter().all(link_fits),
            "link",
        ),
    ];
    checked
        .into_iter()
        .find(|(fine, _)| !fine)
        .map_or(Ok(()), |(_, field)| Err(Invalid(field)))
}

/// Between two fields, and before each link; text that XML allows holds neither.
const FIELD: char = '\u{1f}';
const LINK: char = '\u{1e}';

/// The extras as one text, or nothing when there is nothing to keep.
pub fn encode(extras: &Extras) -> Option<String> {
    if *extras == Extras::default() {
        return None;
    }
    let mut out = [
        extras.elevation.map(|m| m.to_string()).unwrap_or_default(),
        extras.time.map(|t| t.to_string()).unwrap_or_default(),
        extras.symbol.clone(),
        extras.kind.clone(),
        extras.comment.clone(),
        extras.note.clone(),
    ]
    .join(&FIELD.to_string());
    for link in &extras.links {
        out.push(LINK);
        out.push_str(&[&*link.href, &*link.text, &*link.kind].join(&FIELD.to_string()));
    }
    Some(out)
}

/// What [`encode`] wrote; `None` for any other text.
pub fn decode(text: &str) -> Option<Extras> {
    let mut parts = text.split(LINK);
    let fields: Vec<&str> = parts.next()?.split(FIELD).collect();
    let [elevation, time, symbol, kind, comment, note] = *fields.as_slice() else {
        return None;
    };
    let number = |text: &str| (!text.is_empty()).then(|| text.parse());
    let links = parts
        .map(|part| {
            let fields: Vec<&str> = part.split(FIELD).collect();
            let [href, text, kind] = *fields.as_slice() else {
                return None;
            };
            Some(Link {
                href: href.to_owned(),
                text: text.to_owned(),
                kind: kind.to_owned(),
            })
        })
        .collect::<Option<_>>()?;
    Some(Extras {
        elevation: number(elevation).transpose().ok()?,
        time: (!time.is_empty()).then(|| time.parse()).transpose().ok()?,
        symbol: symbol.to_owned(),
        kind: kind.to_owned(),
        comment: comment.to_owned(),
        note: note.to_owned(),
        links,
    })
}

#[cfg(test)]
mod tests;
