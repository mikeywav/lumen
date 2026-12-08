//! Embedded images and sounds. Stored as raw RGBA so no image decoder is needed.

/// App icon (rounded square with the orb)
pub const ICON32: &[u8] = include_bytes!("../assets/icon32.rgba");
pub const ICON64: &[u8] = include_bytes!("../assets/icon64.rgba");
pub const ICON256: &[u8] = include_bytes!("../assets/icon256.rgba");
/// Just the orb, 256x256, used for the intro and the sidebar
pub const ORB256: &[u8] = include_bytes!("../assets/orb256.rgba");
/// Startup sound, generated with tools/make_startup_sound.py
pub const STARTUP_WAV: &[u8] = include_bytes!("../assets/startup.wav");
