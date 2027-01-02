//! The map view that every screen shares (SPEC-0290, ADR-0056): where on the world the screen
//! looks, how a drag or a zoom moves it, and the world map as drawing data. No UI and no GPU.

mod camera;
pub mod controls;
mod draw;
pub mod layers;
pub mod timeline;
mod view;

pub use camera::Camera;
pub use draw::world_picture;
pub use view::{MapView, View};
