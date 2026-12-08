//! Keeps track of processes lumen started itself (e.g. OpenRGB) so that
//! "Quit" really closes everything.

use std::process::Child;
use std::sync::Mutex;

static CHILDREN: Mutex<Vec<Child>> = Mutex::new(Vec::new());
/// OpenRGB instance started by lumen (restarted when the exclude list changes)
static OPENRGB: Mutex<Option<Child>> = Mutex::new(None);

pub fn set_openrgb(child: Child) {
    if let Ok(mut o) = OPENRGB.lock() {
        *o = Some(child);
    }
}

/// Kills our OpenRGB instance. Returns true if one was running.
pub fn kill_openrgb() -> bool {
    if let Ok(mut o) = OPENRGB.lock() {
        if let Some(mut c) = o.take() {
            let _ = c.kill();
            let _ = c.wait();
            return true;
        }
    }
    false
}

/// Is our OpenRGB instance still running?
pub fn owns_openrgb() -> bool {
    OPENRGB
        .lock()
        .ok()
        .and_then(|mut o| o.as_mut().map(|c| matches!(c.try_wait(), Ok(None))))
        .unwrap_or(false)
}

pub fn track(child: Child) {
    if let Ok(mut v) = CHILDREN.lock() {
        v.push(child);
    }
}

/// Kills all tracked processes.
pub fn kill_all() {
    kill_openrgb();
    if let Ok(mut v) = CHILDREN.lock() {
        for c in v.iter_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
        v.clear();
    }
}

/// Mutex name other lumen processes use to tell the service is running.
pub const SERVICE_MUTEX: &str = "Global\\lumen-rgb-single-instance";

/// Is the service still running? (The window closes as soon as it exits.)
#[cfg(windows)]
pub fn service_alive() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND};
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    unsafe {
        match OpenMutexW(
            SYNCHRONIZATION_SYNCHRONIZE,
            false,
            &HSTRING::from(SERVICE_MUTEX),
        ) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            // Access denied means it exists but belongs to an elevated process
            Err(e) => e.code() != ERROR_FILE_NOT_FOUND.to_hresult(),
        }
    }
}

#[cfg(not(windows))]
pub fn service_alive() -> bool {
    true
}

/// Lowercase names of all running processes (e.g. "ngenuity2.exe").
#[cfg(windows)]
pub fn running_processes() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let len = e
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(e.szExeFile.len());
                out.push(String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase());
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(not(windows))]
pub fn running_processes() -> Vec<String> {
    Vec::new()
}
