//! GPU chart renderer.
//!
//! Draws the drawing instructions produced by the `chart` crate with wgpu, evaluating their style
//! rules with mariner settings as shader uniforms. The rules themselves, and their CPU reference,
//! are defined and tested in `chart`.
