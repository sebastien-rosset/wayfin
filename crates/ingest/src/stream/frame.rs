//! A bounded line framer with resynchronisation (SPEC-0020 criteria 1 to 10).

/// Longest line the framer collects: a tag block, its two backslashes and a sentence (SPEC-0020,
/// Decision 3).
pub const MAX_LINE_LEN: usize = 512;

/// What the framer has seen so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FramerStats {
    /// Lines handed over.
    pub lines: u64,
    /// Bytes dropped because they came before the start of a line.
    pub garbage_bytes: u64,
    /// Lines handed over early because a start character came before an end.
    pub cut: u64,
    /// Lines dropped because they passed [`MAX_LINE_LEN`].
    pub overflowed: u64,
}

/// Turns the bytes of a stream into lines, whatever the chunks and whatever noise lies between.
#[derive(Debug, Clone, Default)]
pub struct LineFramer {
    buf: Vec<u8>,
    stats: FramerStats,
}

impl LineFramer {
    /// An empty framer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds a chunk; `line` is called for each whole line, without its end.
    pub fn push(&mut self, chunk: &[u8], line: impl FnMut(&[u8])) {
        let _ = (chunk, line);
    }

    /// Hands over what is collected and not yet ended; the framer is empty afterwards.
    pub fn finish(&mut self, line: impl FnMut(&[u8])) {
        let _ = line;
    }

    /// The counters.
    pub fn stats(&self) -> FramerStats {
        self.stats
    }

    /// Bytes held at the moment; never more than [`MAX_LINE_LEN`].
    pub fn buffered(&self) -> usize {
        self.buf.len()
    }
}

#[cfg(test)]
mod tests;
