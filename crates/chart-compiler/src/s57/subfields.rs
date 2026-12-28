//! The subfields of a field, read one after another (the binary implementation, little-endian).

const UNIT_END: u8 = 0x1f;

/// What is left of a field. Each read returns `None` when the field is too short.
#[derive(Clone, Copy)]
pub(super) struct Subfields<'a>(pub &'a [u8]);

impl<'a> Subfields<'a> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (bytes, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(bytes)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.bytes(N)?.try_into().ok()
    }

    pub fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|[byte]| byte)
    }

    pub fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn i32(&mut self) -> Option<i32> {
        self.array().map(i32::from_le_bytes)
    }

    /// Text of one byte a character, up to its terminator.
    pub fn text(&mut self) -> Option<&'a [u8]> {
        let end = self.0.iter().position(|&byte| byte == UNIT_END)?;
        let text = self.bytes(end)?;
        self.bytes(1)?;
        Some(text)
    }

    /// Text at lexical level 0 (ASCII), 1 (ISO 8859-1) or 2 (UCS-2).
    pub fn text_at(&mut self, level: u8) -> Option<String> {
        match level {
            0 => {
                let text = self.text()?;
                text.is_ascii()
                    .then(|| text.iter().map(|&b| char::from(b)).collect())
            }
            1 => Some(self.text()?.iter().map(|&b| char::from(b)).collect()),
            2 => {
                let mut units = Vec::new();
                loop {
                    match self.u16()? {
                        unit if unit == u16::from(UNIT_END) => break,
                        unit => units.push(unit),
                    }
                }
                String::from_utf16(&units).ok()
            }
            _ => None,
        }
    }
}
