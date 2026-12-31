//! The reference of every setting and document field (SPEC-0250).

pub use config::reference::{Entry, Safer};
pub use config::{Applies, Kind as SettingKind, Literal};

/// What each setting and field means (ADR-0003, the read group). It needs no data directory.
pub trait ReferenceRead {
    /// The kinds: `settings`, then each kind of document.
    fn kinds(&self) -> Vec<&'static str>;

    /// The entries of a kind, by topic and then as declared; `None` where there is no such kind.
    fn entries(&self, kind: &str) -> Option<Vec<Entry>>;
}
