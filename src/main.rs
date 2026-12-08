// Release builds run without a console window, lumen lives in the tray.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::Result;
use lumen::{config, engine, log};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);

    // The UI runs in its own process so the background service stays small.
    if has("--ui") {
        #[cfg(windows)]
        if !ui_single_instance() {
            return Ok(());
        }
        return lumen::ui::run();
    }

    #[cfg(windows)]
    {
        // Service already running: just open the window.
        if !service_single_instance(has("--wait-for-old")) {
            if !has("--background") {
                lumen::tray::open_ui();
            }
            return Ok(());
        }
    }

    lumen::log::reset();
    let path = config::config_path()?;
    lumen::i18n::init_from_config(&path);

    #[cfg(windows)]
    {
        log!(
            "lumen gestartet ({})",
            if lumen::autostart::is_admin() {
                "Administrator"
            } else {
                "limited rights"
            }
        );
        let engine_path = path.clone();
        std::thread::spawn(move || engine::run(&engine_path));
        // Open the window on a normal start, but not when launched by autostart.
        if !has("--background") {
            lumen::tray::open_ui();
        }
        if let Err(e) = lumen::tray::run(path) {
            log!("couldn't create the tray icon: {e:#}");
            loop {
                std::thread::park();
            }
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        log!("lumen running (without tray icon)");
        engine::run(&path)
    }
}

/// Makes sure only one service is running, two of them would fight over the LEDs.
#[cfg(windows)]
fn service_single_instance(wait: bool) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;

    let name = HSTRING::from(lumen::procs::SERVICE_MUTEX);
    let tries = if wait { 50 } else { 1 };
    for _ in 0..tries {
        unsafe {
            if let Ok(h) = CreateMutexW(None, true, &name) {
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    // Leak the handle on purpose, the mutex lives as long as the process.
                    return true;
                }
                let _ = CloseHandle(h);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// Only one window at a time.
#[cfg(windows)]
fn ui_single_instance() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        let ok = CreateMutexW(None, true, w!("Local\\lumen-ui-single-instance")).is_ok();
        ok && GetLastError() != ERROR_ALREADY_EXISTS
    }
}
