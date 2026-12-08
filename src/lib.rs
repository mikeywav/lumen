pub mod assets;
pub mod config;
pub mod detect;
pub mod drivers;
pub mod effects;
pub mod engine;
pub mod i18n;
pub mod log;
pub mod procs;
pub mod themes;
pub mod ui;

#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub mod screen;
#[cfg(windows)]
pub mod smbus;
#[cfg(windows)]
pub mod tray;
