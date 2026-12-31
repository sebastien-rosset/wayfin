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
        let finite = |value: &Option<f32>| value.filter(|v| v.is_finite()).map(f64::from);
        let (low, high) = values
            .iter()
            .filter_map(finite)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
                (low.min(v), high.max(v))
            });
        let offset = if low.is_finite() { low } else { 0.0 };
        // The largest code is MISSING - 1.
        let scale = if high > low {
            (high - low) / f64::from(MISSING - 1)
        } else {
            0.0
        };
        let codes = values
            .iter()
            .flat_map(|value| {
                let code = finite(value).map_or(MISSING, |v| {
                    if scale > 0.0 {
                        // From 0 up to the largest code, so the cast is exact.
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let code = ((v - offset) / scale).round() as u16;
                        code.min(MISSING - 1)
                    } else {
                        0
                    }
                });
                code.to_le_bytes()
            })
            .collect();
        Self {
            offset,
            scale,
            codes,
        }
    }

    /// The value of a point, or `None` when it has none or is outside the chunk.
    #[must_use]
    pub fn value(&self, index: usize) -> Option<f64> {
        let at = index.checked_mul(2)?;
        let code = u16::from_le_bytes(*self.codes.get(at..)?.first_chunk::<2>()?);
        (code != MISSING).then(|| self.offset + f64::from(code) * self.scale)
    }
}

#[cfg(test)]
mod tests;
