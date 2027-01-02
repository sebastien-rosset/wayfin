//! A bounded line framer with resynchronisation (SPEC-0020 criteria 1 to 10).

use crate::nmea0183::STANDARD_SENTENCE_LEN;
use crate::nmea0183::tag::MAX_TAG_BLOCK_LEN;

/// Longest line the framer collects: a tag block, its two backslashes and a sentence (SPEC-0020,
/// Decision 3).
pub const MAX_LINE_LEN: usize = 512;

/// Longest frame of an Actisense binary stream or file: a `0xD0` frame of the longest message the
/// transport protocol carries, 1785 bytes, with its command, length, header and checksum, and room
/// for a file's record type (SPEC-0107).
pub const MAX_BINARY_FRAME_LEN: usize = 1800;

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
    /// Lines handed over whose sentence was longer than the standard allows (SPEC-0029).
    pub over_standard: u64,
}

/// Whether the framer is collecting a line or dropping the rest of one it gave up on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Collecting,
    /// After an overflow: everything up to the next line end or start character is dropped.
    Discarding,
}

/// How a stream's bytes become lines (SPEC-0025).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Framing {
    /// NMEA 0183: a line starts at `$`, `!` or `\\` and a start character before an end cuts it.
    #[default]
    Nmea0183,
    /// Text lines (NMEA 2000 gateways): a line is the bytes between line ends, whatever they are.
    Text,
    /// The binary frames of an Actisense gateway: what lies between `DLE STX` and `DLE ETX`, with a
    /// doubled `DLE` undone (SPEC-0096).
    ActisenseBinary,
    /// A file of an Actisense gateway: the binary frames, and the `.ebl` records between `ESC SOH`
    /// and `ESC LF`, of which those holding a frame are handed over as that frame (SPEC-0116).
    ActisenseLog,
}

/// Turns the bytes of a stream into lines, whatever the chunks and whatever noise lies between.
///
/// A line starts at `$`, `!` or `\` (a tag block) and ends at a carriage return or a line feed; a
/// start character before an end cuts the line (SPEC-0020, Decision 2). Nothing is allocated per line
/// and no more than [`MAX_LINE_LEN`] bytes are held, or [`MAX_BINARY_FRAME_LEN`] of a binary frame.
#[derive(Debug, Clone, Default)]
pub struct LineFramer {
    framing: Framing,
    buf: Vec<u8>,
    mode: Mode,
    /// The line began with a backslash and its closing one has not come.
    in_tag: bool,
    /// A `$` or `!` has been collected outside a tag block.
    sentence: bool,
    /// A `DLE` of a binary stream waits for the byte that says what it means.
    escaped: bool,
    /// A binary frame has started and not ended.
    in_frame: bool,
    /// An `.ebl` record has started and not ended.
    in_record: bool,
    /// An `ESC` waits for the byte that says what it means.
    record_mark: bool,
    /// Where in the buffer that `$` or `!` is (SPEC-0029).
    sentence_start: usize,
    stats: FramerStats,
}

impl LineFramer {
    /// An empty framer for NMEA 0183.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty framer with the given framing.
    pub fn with_framing(framing: Framing) -> Self {
        Self {
            framing,
            ..Self::default()
        }
    }

    /// Feeds a chunk; `line` is called for each whole line, without its end.
    pub fn push(&mut self, chunk: &[u8], mut line: impl FnMut(&[u8])) {
        for &byte in chunk {
            self.byte(byte, &mut line);
        }
    }

    /// Hands over the line that is collected and not yet ended; the framer is empty afterwards. A
    /// binary frame is kept, as it may go on (SPEC-0096).
    pub fn finish(&mut self, mut line: impl FnMut(&[u8])) {
        // A binary frame ends at its end mark, not where a datagram does: what has come stays.
        if matches!(
            self.framing,
            Framing::ActisenseBinary | Framing::ActisenseLog
        ) {
            return;
        }
        if self.mode == Mode::Collecting {
            self.emit(&mut line);
        }
        self.reset();
    }

    /// The counters.
    pub fn stats(&self) -> FramerStats {
        self.stats
    }

    /// Bytes held at the moment; never more than the framing's limit.
    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    fn reset(&mut self) {
        self.buf.clear();
        self.mode = Mode::Collecting;
        self.in_tag = false;
        self.sentence = false;
        self.in_frame = false;
        self.escaped = false;
        self.in_record = false;
        self.record_mark = false;
    }

    /// Hands over the collected line, if there is one, and empties the buffer.
    fn emit(&mut self, line: &mut impl FnMut(&[u8])) {
        if !self.buf.is_empty() {
            self.stats.lines += 1;
            if self.sentence
                && self.buf.len().saturating_sub(self.sentence_start) > STANDARD_SENTENCE_LEN
            {
                self.stats.over_standard += 1;
            }
            line(&self.buf);
        }
        self.reset();
    }

    fn overflow(&mut self) {
        self.stats.overflowed += 1;
        self.reset();
        self.mode = Mode::Discarding;
    }

    fn byte(&mut self, byte: u8, line: &mut impl FnMut(&[u8])) {
        if self.framing == Framing::Text {
            self.text_byte(byte, line);
            return;
        }
        if self.framing == Framing::ActisenseBinary {
            self.binary_byte(byte, line);
            return;
        }
        if self.framing == Framing::ActisenseLog {
            self.log_byte(byte, line);
            return;
        }
        let end = matches!(byte, b'\r' | b'\n');
        let start = matches!(byte, b'$' | b'!');
        if self.mode == Mode::Discarding {
            if end {
                self.reset();
            } else if start {
                self.reset();
                self.begin(byte);
            }
            return;
        }
        if end {
            self.emit(line);
        } else if self.buf.is_empty() {
            if start || byte == b'\\' {
                self.begin(byte);
            } else {
                self.stats.garbage_bytes += 1;
            }
        } else if self.in_tag {
            if byte == b'\\' {
                self.in_tag = false;
            } else if self.buf.len() > MAX_TAG_BLOCK_LEN {
                self.overflow();
                return;
            }
            self.buf.push(byte);
        } else if start && self.sentence {
            // The end of the sentence before was lost.
            self.stats.cut += 1;
            self.emit(line);
            self.begin(byte);
            return;
        } else {
            if start {
                self.sentence = true;
                self.sentence_start = self.buf.len();
            }
            self.buf.push(byte);
        }
        if self.buf.len() >= MAX_LINE_LEN {
            self.overflow();
        }
    }

    /// One byte of a text stream: a line is what lies between line ends; one of
    /// [`MAX_LINE_LEN`] bytes or more is dropped whole.
    fn text_byte(&mut self, byte: u8, line: &mut impl FnMut(&[u8])) {
        if matches!(byte, b'\r' | b'\n') {
            if self.mode == Mode::Collecting {
                self.emit(line);
            }
            self.reset();
            return;
        }
        if self.mode == Mode::Discarding {
            return;
        }
        self.buf.push(byte);
        if self.buf.len() >= MAX_LINE_LEN {
            self.overflow();
        }
    }

    /// One byte of a binary stream (SPEC-0096, criterion 1).
    fn binary_byte(&mut self, byte: u8, line: &mut impl FnMut(&[u8])) {
        const STX: u8 = 0x02;
        const ETX: u8 = 0x03;
        const DLE: u8 = 0x10;
        let data = if self.escaped {
            self.escaped = false;
            match byte {
                STX => {
                    if self.in_frame {
                        self.stats.cut += 1;
                    }
                    self.reset();
                    self.in_frame = true;
                    return;
                }
                ETX => {
                    if self.in_frame {
                        self.emit(line);
                    }
                    self.reset();
                    return;
                }
                // Outside a frame the second of two may start a mark.
                DLE if !self.in_frame => {
                    self.stats.garbage_bytes += 1;
                    self.escaped = true;
                    return;
                }
                DLE => Some(DLE),
                _ => None,
            }
        } else if byte == DLE {
            self.escaped = true;
            return;
        } else {
            Some(byte)
        };
        match data {
            Some(data) if self.in_frame => {
                self.buf.push(data);
                if self.buf.len() >= MAX_BINARY_FRAME_LEN {
                    self.stats.overflowed += 1;
                    self.reset();
                }
            }
            // A bad escape ends the frame; anything outside a frame is noise.
            _ => {
                self.stats.garbage_bytes += 1;
                self.reset();
            }
        }
    }

    /// One byte of an Actisense file: `.ebl` records around binary frames (SPEC-0116,
    /// criterion 2). Inside a frame the record marks are data, and inside a record the frame's.
    fn log_byte(&mut self, byte: u8, line: &mut impl FnMut(&[u8])) {
        const SOH: u8 = 0x01;
        const LF: u8 = 0x0A;
        const ESC: u8 = 0x1B;
        if std::mem::take(&mut self.record_mark) {
            match byte {
                SOH => {
                    if self.in_record {
                        self.stats.cut += 1;
                    }
                    self.reset();
                    self.in_record = true;
                }
                LF if self.in_record => self.record_end(line),
                ESC if self.in_record => self.record_data(ESC),
                _ if self.in_record => self.reset(),
                // Not a mark: the `ESC` was noise and the byte is read by itself.
                _ => {
                    self.stats.garbage_bytes += 1;
                    self.log_byte(byte, line);
                }
            }
        } else if byte == ESC && !self.in_frame && !self.escaped {
            self.record_mark = true;
        } else if self.in_record {
            self.record_data(byte);
        } else {
            self.binary_byte(byte, line);
        }
    }

    fn record_data(&mut self, byte: u8) {
        self.buf.push(byte);
        if self.buf.len() >= MAX_BINARY_FRAME_LEN {
            self.stats.overflowed += 1;
            self.reset();
        }
    }

    /// A record of type `0x07` is a frame without its checksum, which is added; others are dropped.
    fn record_end(&mut self, line: &mut impl FnMut(&[u8])) {
        const FRAME: u8 = 0x07;
        if self.buf.len() > 1 && self.buf[0] == FRAME {
            self.buf.remove(0);
            let sum = self.buf.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
            self.buf.push(sum.wrapping_neg());
            self.emit(line);
        }
        self.reset();
    }

    /// Starts a line with `byte`, which is a start character or a backslash.
    fn begin(&mut self, byte: u8) {
        self.buf.push(byte);
        self.in_tag = byte == b'\\';
        self.sentence = !self.in_tag;
        self.sentence_start = 0;
    }
}

#[cfg(test)]
mod tests;
