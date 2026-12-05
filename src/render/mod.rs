//! Host-side renderer code that the 3D cards share: the 3dfx cards
//! (`voodoo`) and the ToadForce (`toadforce`). What lives here does the
//! same host job for both and isn't tied to how either card draws: what
//! a card draws stays in its own module (#2937).
//!
//! - `pool`: the raster threads, which draw the rows of a frame in turn.
//! - `readback`: reading a buffer back from the host's OpenGL.

pub mod pool;
#[cfg(feature = "voodoo-gl")]
pub mod readback;
