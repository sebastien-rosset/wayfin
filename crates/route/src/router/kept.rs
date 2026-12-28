//! What was built of the areas last solved (SPEC-0199, criterion 14).

/// The routing indexes of the areas last solved.
#[derive(Debug, Default)]
pub struct Kept;

impl Kept {
    /// Keeps no more than this many triangles.
    #[must_use]
    pub fn holding(_most: usize) -> Self {
        Self
    }
}
