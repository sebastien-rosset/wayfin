//! GPU chart renderer.
//!
//! Draws the drawing instructions produced by the `chart` crate with wgpu. Contains no portrayal
//! logic: what to draw is decided and tested in `chart`; this crate decides only how to draw it.
