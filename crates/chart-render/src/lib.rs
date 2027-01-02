//! GPU chart renderer.
//!
//! Draws the drawing data of a chart picture with wgpu (SPEC-0282, ADR-0053). What is drawn is
//! decided in `chart`; nothing here knows what a shape means.

mod gpu;
mod mesh;
mod png;
mod scene;
mod stamps;
mod text;
mod turned;

pub use gpu::{RenderError, Renderer};
pub use scene::Scene;
