//! Tiny logger that writes lumen.log next to the exe.
//! Release builds have no console, so this is the only way to see what's going on.

use std::fs::OpenOptions;
use std::io::Write;

fn path() -> Option<std::path::PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("lumen.log"))
}

/// Clears the log on startup so it doesn't grow forever.
pub fn reset() {
    if let Some(p) = path() {
        let _ = std::fs::write(p, "");
    }
}

pub fn line(msg: &str) {
    println!("{msg}");
    if let Some(p) = path() {
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{msg}");
        }
    }
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::log::line(&format!($($arg)*)) };
}
