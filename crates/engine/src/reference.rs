//! Every declaration's reference, collected (SPEC-0250).

use config::document::DocumentType;
use config::reference::{SETTINGS, document, settings};
use engine_api::{Entry, ReferenceRead};

/// Every kind of document, by the name of its schema and its page.
pub(crate) const DOCUMENTS: [(&str, &DocumentType); 6] = [
    ("routing-profile", &route::profile::DOCUMENT),
    ("connection", &crate::inputs::documents::DOCUMENT),
    ("action", &crate::actions::documents::DOCUMENT),
    ("anchor", &crate::anchor::DOCUMENT),
    ("limit", &crate::limits::DOCUMENT),
    ("recording", &crate::recording::documents::DOCUMENT),
];

/// The reference of the declarations of this build.
#[derive(Debug, Clone, Copy)]
pub struct Reference;

impl ReferenceRead for Reference {
    fn kinds(&self) -> Vec<&'static str> {
        std::iter::once(SETTINGS)
            .chain(DOCUMENTS.iter().map(|(kind, _)| *kind))
            .collect()
    }

    fn entries(&self, kind: &str) -> Option<Vec<Entry>> {
        if kind == SETTINGS {
            return Some(settings(&crate::config::definitions()));
        }
        DOCUMENTS
            .iter()
            .find(|(name, _)| *name == kind)
            .map(|(name, of)| document(name, of))
    }
}
