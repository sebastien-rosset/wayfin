//! What bars some boats, by where it is, so that a leg is tested only against what is near it.

#[cfg(test)]
mod tests;

use chart::plane::Plane;

use super::{Barrier, Span};

/// What bars some boats in an area.
#[derive(Debug)]
pub(super) struct Bars {
    all: Vec<Barrier>,
}

impl Bars {
    pub(super) fn new(all: Vec<Barrier>) -> Self {
        Self { all }
    }

    /// Whether `test` says so of any thing whose box may come within `reach` metres of the box of
    /// the leg. Every thing that does is given to `test`, once.
    pub(super) fn any(
        &self,
        _plane: &Plane,
        _leg: Span,
        _reach: f64,
        test: impl FnMut(&Barrier) -> bool,
    ) -> bool {
        self.all.iter().any(test)
    }
}
