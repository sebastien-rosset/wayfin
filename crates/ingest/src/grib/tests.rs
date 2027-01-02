//! SPEC-0219. The files are in `tests/grib2/` (see its `README.md`).

/// SPEC-0225: unstructured grids.
mod cells;
/// SPEC-0288: GRIB edition 1.
mod edition1;
/// Criteria 8 and 9: files that are refused, and bytes that must not panic.
mod hostile;
/// SPEC-0224: Lambert conformal grids.
mod lambert;
/// SPEC-0355: cloud layers, precipitation type and visibility.
mod layers;
/// SPEC-0341: polar stereographic and Mercator grids.
mod projected;
/// Criteria 1 to 5: what is read, against what ecCodes reads.
mod reading;
/// Criteria 6 and 7: what is skipped or refused.
mod skipping;
/// SPEC-0305: cloud cover and precipitation.
mod sky;
/// The `*.expected` parser and the GRIB2 byte editing the other modules use.
mod support;
/// Variants of the encodings, dates, grids and framing.
mod variants;
