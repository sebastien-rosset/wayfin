//! Whether the controls lie over the chart, apart from any toolkit (SPEC-0319).

/// How long the controls stay when nothing uses them.
pub const SHOWN_SECONDS: u64 = 6;

/// The menu button and the folded time slider of one screen.
#[derive(Debug)]
pub struct Controls {
    shown: bool,
}

impl Default for Controls {
    fn default() -> Self {
        Self::new()
    }
}

impl Controls {
    /// They are there at start, so that they can be found.
    #[must_use]
    pub fn new() -> Self {
        Self { shown: true }
    }

    /// Whether they lie over the chart.
    #[must_use]
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// A tap on the chart.
    pub fn tap(&mut self) {
        self.shown = !self.shown;
    }

    /// Brings them.
    pub fn show(&mut self) {
        self.shown = true;
    }

    /// They have been there for [`SHOWN_SECONDS`]. `in_use` is whether something opened from
    /// them is still open.
    pub fn rest(&mut self, in_use: bool) {
        self.shown &= in_use;
    }
}

#[cfg(test)]
mod tests;
