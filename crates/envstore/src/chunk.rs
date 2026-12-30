//! A chunk: the values of one tile of a field, as 16-bit integers with a scale and an offset
//! (ADR-0007).

/// The points along each side of a tile.
pub const TILE: usize = 64;
/// The code of a point with no value.
pub const MISSING: u16 = u16::MAX;

/// Packed values.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    /// The value of code 0.
    pub offset: f64,
    /// The value of one step of the code.
    pub scale: f64,
    /// One code a point, little-endian.
    pub codes: Vec<u8>,
}

impl Chunk {
    /// Packs values. A value that is not finite is missing.
    #[must_use]
    pub fn pack(values: &[Option<f32>]) -> Self {
        let _ = values;
        Self {
            offset: 0.0,
            scale: 0.0,
            codes: Vec::new(),
        }
    }

    /// The value of a point, or `None` when it has none or is outside the chunk.
    #[must_use]
    pub fn value(&self, index: usize) -> Option<f64> {
        let _ = index;
        None
    }
}

#[cfg(test)]
mod tests;
