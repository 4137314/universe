//! Pixel-art 3D rendering.
//!
//! The world is drawn by a 3D camera into a low-resolution canvas texture, which
//! a second camera upscales to the window with nearest-neighbour filtering at an
//! integer scale. Pixel density therefore stays constant and crisp, and the GPU
//! cost of the 3D pass scales with the canvas, not the window: that is what lets
//! the same build run on an integrated Intel GPU and on a modern gaming card.

pub mod atmosphere;
pub mod chunks;
pub mod lifecycle;
pub mod pixel;
pub mod quality;

pub use atmosphere::AtmospherePlugin;
pub use chunks::{AtlasImage, ChunkStreamingPlugin, DirtyChunks, WorldGen};
pub use lifecycle::{InWorld, WorldLifecyclePlugin, WorldLoad, WorldLoaded, WorldReady};
pub use pixel::{PixelCanvasPlugin, WorldCamera};
pub use quality::Quality;
